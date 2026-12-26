using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Http;
using System.Net.Sockets;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Newtonsoft.Json.Linq;
using Starzline.Core;

namespace Starzline.Ai
{
    sealed class AiProvider { public string id, name, url, model; public bool needsKey; }

    /// <summary>Talks to any service that speaks the OpenAI chat format. Keys are encrypted for this Windows account.</summary>
    static class AiClient
    {
        public static readonly AiProvider[] Providers =
        {
            new AiProvider { id = "openrouter", name = "OpenRouter", url = "https://openrouter.ai/api/v1", model = "openrouter/free", needsKey = true },
            new AiProvider { id = "freellmapi", name = "FreeLLMAPI on this PC", url = "http://localhost:3001/v1", model = "auto", needsKey = true },
            new AiProvider { id = "ollama", name = "Ollama on this PC", url = "http://localhost:11434/v1", model = "qwen3:4b", needsKey = false },
            new AiProvider { id = "custom", name = "Custom", url = "", model = "", needsKey = false },
        };
        static readonly Lazy<HttpClient> http = new Lazy<HttpClient>(() => { ServicePointManager.SecurityProtocol |= SecurityProtocolType.Tls12; return new HttpClient { Timeout = TimeSpan.FromMinutes(5) }; });
        static readonly byte[] Salt = Encoding.UTF8.GetBytes("Starzline.Orb");

        public static AiProvider Provider => Providers.FirstOrDefault(p => p.id == Settings.Current.aiProvider) ?? Providers[0];
        public static string BaseUrl => (string.IsNullOrWhiteSpace(Settings.Current.aiBaseUrl) || Provider.id == "openrouter" ? Provider.url : Settings.Current.aiBaseUrl.Trim()).TrimEnd('/');
        public static string Model => string.IsNullOrWhiteSpace(Settings.Current.aiModel) ? Provider.model : Settings.Current.aiModel.Trim();
        static string KeyFile => AppPaths.File("orb-" + Provider.id + ".key");
        public static bool HasKey => File.Exists(KeyFile);
        public static bool Ready => BaseUrl != "" && (!Provider.needsKey || HasKey);

        public static void SetKey(string key)
        {
            if (string.IsNullOrWhiteSpace(key)) { try { File.Delete(KeyFile); } catch { } return; }
            File.WriteAllBytes(KeyFile, ProtectedData.Protect(Encoding.UTF8.GetBytes(key.Trim()), Salt, DataProtectionScope.CurrentUser));
        }
        static string Key() { try { return HasKey ? Encoding.UTF8.GetString(ProtectedData.Unprotect(File.ReadAllBytes(KeyFile), Salt, DataProtectionScope.CurrentUser)) : null; } catch { return null; } }

        static void CheckAddress()
        {
            // a key or page text must not cross the network unencrypted
            if (!Uri.TryCreate(BaseUrl, UriKind.Absolute, out var u) || !(u.Scheme == "https" || u.Scheme == "http" && u.IsLoopback)) throw new AiException("The provider address must start with https://, unless it runs on this PC.");
        }

        static HttpRequestMessage Request(HttpMethod m, string path, JObject body = null)
        {
            CheckAddress(); var r = new HttpRequestMessage(m, BaseUrl + path); var k = Key(); if (k != null) r.Headers.TryAddWithoutValidation("Authorization", "Bearer " + k);
            if (Provider.id == "openrouter") r.Headers.TryAddWithoutValidation("X-Title", "Starzline Browser");
            if (body != null) r.Content = new StringContent(body.ToString(Newtonsoft.Json.Formatting.None), Encoding.UTF8, "application/json"); return r;
        }

        static AiException Explain(int code, string body)
        {
            string detail = null; try { detail = (string)JObject.Parse(body)["error"]?["message"]; } catch { }
            if (code == 401 || code == 403) return new AiException(Provider.name + " didn't accept the key. Connect again in Settings.");
            if (code == 429) return new AiException(Provider.id == "openrouter" ? "You've hit OpenRouter's free limit (20 requests a minute, 50 a day). Wait a little, or choose another provider in Settings." : "The provider says that's too many requests. Wait a little and try again.");
            if (code == 404) return new AiException("The provider doesn't have the model “" + Model + "”. Choose another in Settings.");
            return new AiException("The provider returned an error" + (detail == null ? " (" + code + ")." : ": " + (detail.Length > 200 ? detail.Substring(0, 200) + "…" : detail)));
        }

        /// <summary>Sends the conversation and streams text back. Returns the finished assistant message, with any tool calls.</summary>
        public static async Task<JObject> ChatAsync(JArray messages, JArray tools, Action<string> onText, CancellationToken stop)
        {
            var body = new JObject { ["model"] = Model, ["messages"] = messages, ["tools"] = tools, ["stream"] = true };
            if (Provider.id == "openrouter") { body["provider"] = new JObject { ["sort"] = "throughput" }; body["reasoning"] = new JObject { ["effort"] = "low" }; } // ask for the fastest host, and less thinking aloud
            HttpResponseMessage res;
            try { res = await http.Value.SendAsync(Request(HttpMethod.Post, "/chat/completions", body), HttpCompletionOption.ResponseHeadersRead, stop); }
            catch (HttpRequestException) { throw new AiException(new Uri(BaseUrl).IsLoopback ? Provider.name + " isn't answering at " + BaseUrl + ". Is it running?" : "Couldn't reach " + Provider.name + ". Check your connection."); }
            using (res)
            {
                if (!res.IsSuccessStatusCode) throw Explain((int)res.StatusCode, await res.Content.ReadAsStringAsync());
                var text = new StringBuilder(); var calls = new SortedDictionary<int, JObject>();
                using (stop.Register(res.Dispose)) using (var r = new StreamReader(await res.Content.ReadAsStreamAsync(), Encoding.UTF8))
                    try
                    {
                        string line;
                        while ((line = await r.ReadLineAsync()) != null)
                        {
                            if (!line.StartsWith("data:")) continue; var d = line.Substring(5).Trim(); if (d == "[DONE]") break; var j = JObject.Parse(d);
                            if (j["error"] is JObject err) throw Explain((int?)(err["code"]?.Type == JTokenType.Integer ? err["code"] : null) ?? 500, j.ToString());
                            var delta = (j["choices"] as JArray)?.FirstOrDefault()?["delta"]; if (delta == null) continue;
                            if (delta["content"]?.Type == JTokenType.String && (string)delta["content"] != "") { text.Append((string)delta["content"]); onText(text.ToString()); }
                            foreach (var c in delta["tool_calls"] as JArray ?? new JArray())
                            {
                                var i = (int?)c["index"] ?? calls.Count; if (!calls.TryGetValue(i, out var call)) calls[i] = call = new JObject { ["id"] = "", ["type"] = "function", ["function"] = new JObject { ["name"] = "", ["arguments"] = "" } };
                                if (!string.IsNullOrEmpty((string)c["id"])) call["id"] = c["id"]; var f = c["function"]; if (f == null) continue; call["function"]["name"] = (string)call["function"]["name"] + (string)f["name"]; call["function"]["arguments"] = (string)call["function"]["arguments"] + (string)f["arguments"];
                            }
                        }
                    }
                    catch (Exception ex) when (stop.IsCancellationRequested && !(ex is OperationCanceledException)) { throw new OperationCanceledException(stop); }
                var msg = new JObject { ["role"] = "assistant", ["content"] = text.ToString() };
                if (calls.Count > 0) { var n = 0; foreach (var c in calls.Values) if ((string)c["id"] == "") c["id"] = "call_" + n++; msg["tool_calls"] = new JArray(calls.Values); }
                return msg;
            }
        }

        public static async Task<List<string>> ModelsAsync()
        {
            using (var res = await http.Value.SendAsync(Request(HttpMethod.Get, "/models")))
            {
                if (!res.IsSuccessStatusCode) throw Explain((int)res.StatusCode, ""); var data = (JArray)JObject.Parse(await res.Content.ReadAsStringAsync())["data"];
                if (Provider.id != "openrouter") return data.Select(m => (string)m["id"]).ToList();
                // only models that are free right now and can use tools
                return data.Where(m => (string)m["pricing"]?["prompt"] == "0" && (string)m["pricing"]?["completion"] == "0" && (m["supported_parameters"] as JArray ?? new JArray()).Any(x => (string)x == "tools")).Select(m => (string)m["id"]).OrderBy(x => x != "openrouter/free").ThenBy(x => x).ToList();
            }
        }

        /// <summary>A local model stays in memory for minutes after use. Ask Ollama to drop it as soon as the panel closes.</summary>
        public static async void ReleaseLocalModel()
        {
            if (Provider.id != "ollama") return;
            try { var root = new Uri(BaseUrl).GetLeftPart(UriPartial.Authority); await http.Value.PostAsync(root + "/api/generate", new StringContent(new JObject { ["model"] = Model, ["keep_alive"] = 0 }.ToString(), Encoding.UTF8, "application/json")); } catch { }
        }

        static CancellationTokenSource connecting;
        /// <summary>OpenRouter's sign-in: the person approves in a tab, and a key comes back to this PC. No copying keys around.</summary>
        public static async Task ConnectAsync(Action<string> open)
        {
            connecting?.Cancel(); var stop = connecting = new CancellationTokenSource(TimeSpan.FromMinutes(10)); var verifier = Random(48); var state = Random(16);
            string challenge; using (var sha = SHA256.Create()) challenge = B64(sha.ComputeHash(Encoding.ASCII.GetBytes(verifier)));
            var l = new TcpListener(IPAddress.Loopback, 0); l.Start(); var port = ((IPEndPoint)l.LocalEndpoint).Port;
            try
            {
                open("https://openrouter.ai/auth?callback_url=" + Uri.EscapeDataString("http://localhost:" + port + "/callback") + "&code_challenge=" + challenge + "&code_challenge_method=S256&state=" + state + "&key_label=Starzline");
                string code = null;
                using (stop.Token.Register(l.Stop))
                    while (code == null)
                    {
                        TcpClient c; try { c = await l.AcceptTcpClientAsync(); } catch (Exception) when (stop.IsCancellationRequested) { throw new OperationCanceledException(); }
                        using (c) using (var s = c.GetStream()) using (var r = new StreamReader(s))
                        {
                            var parts = ((await r.ReadLineAsync()) ?? "").Split(' '); var q = parts.Length > 1 && Uri.TryCreate("http://localhost" + parts[1], UriKind.Absolute, out var u) ? u.Query.TrimStart('?').Split('&').Select(x => x.Split(new[] { '=' }, 2)).Where(x => x.Length == 2).GroupBy(x => x[0]).ToDictionary(x => x.Key, x => Uri.UnescapeDataString(x.First()[1])) : new Dictionary<string, string>();
                            if (q.TryGetValue("state", out var st) && st == state) q.TryGetValue("code", out code);
                            var html = Encoding.UTF8.GetBytes("<!doctype html><meta charset=utf-8><title>Orb</title><body style='font:16px Segoe UI;background:#20283F;color:#EDF0FA;padding:15vh 12vw'><h2>" + (code != null ? "Connected" : "That link didn't work") + "</h2><p>" + (code != null ? "You can close this tab and go back to Orb." : "Start again from the Orb panel.") + "</p>");
                            var head = Encoding.ASCII.GetBytes("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: " + html.Length + "\r\nConnection: close\r\n\r\n"); await s.WriteAsync(head, 0, head.Length); await s.WriteAsync(html, 0, html.Length);
                        }
                    }
                var res = await http.Value.PostAsync("https://openrouter.ai/api/v1/auth/keys", new StringContent(new JObject { ["code"] = code, ["code_verifier"] = verifier, ["code_challenge_method"] = "S256" }.ToString(), Encoding.UTF8, "application/json"));
                if (!res.IsSuccessStatusCode) throw new AiException("OpenRouter didn't finish connecting. Try again."); var key = (string)JObject.Parse(await res.Content.ReadAsStringAsync())["key"]; Settings.Set("aiProvider", "openrouter"); SetKey(key); Settings.Touch("aiProvider");
            }
            finally { l.Stop(); }
        }
        static string Random(int n) { var b = new byte[n]; using (var r = RandomNumberGenerator.Create()) r.GetBytes(b); return B64(b); }
        static string B64(byte[] b) => Convert.ToBase64String(b).TrimEnd('=').Replace('+', '-').Replace('/', '_');
    }

    sealed class AiException : Exception { public AiException(string m) : base(m) { } }
}
