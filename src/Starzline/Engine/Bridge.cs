using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.Web.WebView2.Core;
using Newtonsoft.Json.Linq;
using Starzline.Ai;
using Starzline.Core;
using Starzline.Import;
using Starzline.Memory;
using Starzline.UI;

namespace Starzline.Engine
{
    /// <summary>
    /// The only door between starzline:// pages and the program. Each request names a command from this list;
    /// messages from anything other than our own pages are dropped before they get here.
    /// </summary>
    static class Bridge
    {
        delegate Task<object> Command(BrowserTab tab, JObject a);
        static readonly Dictionary<string, Command> Commands = new Dictionary<string, Command>();
        static void On(string name, Func<BrowserTab, JObject, object> f) => Commands[name] = (t, a) => Task.FromResult(f(t, a));
        static void OnAsync(string name, Command f) => Commands[name] = f;
        // a private window's pages may not see or change what's saved
        static readonly HashSet<string> PrivateOk = new HashSet<string> { "init", "go", "suggest", "open", "settings.get", "downloads", "downloads.do", "memory", "memory.do" };

        public static async void Handle(BrowserTab tab, string source, string json)
        {
            JToken id = null;
            try
            {
                var m = JObject.Parse(json); id = m["id"]; var name = (string)m["cmd"]; if (!Commands.TryGetValue(name ?? "", out var f) || tab.Private && !PrivateOk.Contains(name)) throw new ArgumentException("Not available here");
                var r = await f(tab, m["args"] as JObject ?? new JObject()); Send(tab, source, new JObject { ["id"] = id, ["result"] = r == null ? JValue.CreateNull() : JToken.FromObject(r) });
            }
            catch (Exception ex) { if (!(ex is ArgumentException || ex is AiException)) Log.Error("Bridge", ex); Send(tab, source, new JObject { ["id"] = id, ["error"] = ex.Message }); }
        }
        static void Send(BrowserTab t, string source, JObject o) { try { if (t.Core != null && t.Core.Source.StartsWith("starzline://")) t.Core.PostWebMessageAsJson(o.ToString(Newtonsoft.Json.Formatting.None)); } catch (Exception ex) when (ex is InvalidOperationException || ex is System.Runtime.InteropServices.COMException) { } }

        static object Entry(HistoryEntry h) => new { h.id, h.url, h.title, h.time, shown = Omnibox.Display(h.url) };
        static BrowserTab Any => App.AllTabs.First(t => t.Core != null && !t.Private);

        static Bridge()
        {
            On("init", (t, a) => new { settings = t.Private ? null : Settings.ToJson(), dark = t.Private || Theme.IsDark, engine = SearchEngines.Name, version = App.Version, runtime = BrowserEngine.RuntimeVersion(), isPrivate = t.Private });
            On("settings.get", (t, a) => t.Private ? null : Settings.ToJson());
            On("settings.set", (t, a) => { Settings.Set((string)a["key"], a["value"]); return Settings.ToJson(); });
            On("theme", (t, a) => new { dark = Theme.IsDark, accent = Theme.AccentHex(false), onAccent = Theme.OnAccentHex(false), accentText = Theme.AccentTextHex(false) });
            On("engines", (t, a) => SearchEngines.All.Select(e => new { id = e.Key, name = e.Value.Name }));
            On("go", (t, a) => { var r = Omnibox.Resolve((string)a["text"]); t.Window.Dispatcher.BeginInvoke((Action)(() => { if ((bool?)a["newTab"] == true) t.Window.OpenTab(r.Url, true, t); else t.Navigate(r, true); })); return null; });
            On("open", (t, a) => { t.Window.OpenInternal((string)a["page"]); return null; });
            On("run", (t, a) => { var ok = new[] { "newPrivate", "assistant", "suspendOthers", "newTab" }; var c = (string)a["command"]; if (ok.Contains(c)) t.Window.Dispatcher.BeginInvoke((Action)(() => t.Window.Run(c))); return null; });
            OnAsync("suggest", async (t, a) =>
            {
                var q = (string)a["text"] ?? ""; if (q.Trim() == "") return new object[0]; var local = t.Private ? new List<Suggestion>() : Suggest.Local(q, new (int, string, string)[0]).Skip(1).Take(3).ToList(); var web = new List<string>();
                if (!t.Private && Suggest.MaySend(q)) try { web = await Suggest.OnlineAsync(q, CancellationToken.None); } catch { }
                return web.Take(5).Select(w => new { kind = "search", text = w, url = SearchEngines.UrlFor(w), detail = "" }).Concat(local.Select(l => new { kind = l.Kind, text = l.Text, url = l.Url, detail = l.Detail })).ToList();
            });
            // new tab page
            On("recent", (t, a) => { var seen = new HashSet<string>(); return History.Recent(60).Where(h => !h.url.StartsWith("https://www.google.com/search") && seen.Add(Omnibox.HostOf(h.url))).Take(6).Select(Entry).ToList(); });
            OnAsync("background.pick", async (t, a) =>
            {
                await System.Windows.Threading.Dispatcher.Yield(); var d = new Microsoft.Win32.OpenFileDialog { Filter = "Pictures|*.jpg;*.jpeg;*.png;*.bmp;*.webp;*.gif", Title = "Choose a background" }; if (d.ShowDialog(t.Window) != true) return false;
                await Task.Run(() => ShrinkImage(d.FileName, AppPaths.File("background.img"))); Settings.Set("background", "image"); return true;
            });
            // history
            On("history", (t, a) => History.Search((string)a["text"], (long?)a["from"] ?? 0, (long?)a["to"] ?? 0, 150, (int?)a["offset"] ?? 0).Select(Entry).ToList());
            On("history.delete", (t, a) => { foreach (var i in a["ids"]) History.DeleteVisit((long)i); return null; });
            // bookmarks
            On("bookmarks", (t, a) => Bookmarks.Root);
            On("bookmarks.search", (t, a) => Bookmarks.Search((string)a["text"], 200));
            On("bookmarks.add", (t, a) => { var url = (string)a["url"]; return Bookmarks.Add((string)a["title"], url == null ? null : Web(url), (string)a["folder"]); });
            On("bookmarks.edit", (t, a) => { var url = (string)a["url"]; Bookmarks.Edit((string)a["id"], (string)a["title"], url == null ? null : Web(url)); return null; });
            On("bookmarks.remove", (t, a) => { Bookmarks.Remove((string)a["id"]); return null; });
            On("bookmarks.move", (t, a) => { Bookmarks.Move((string)a["id"], (string)a["folder"], (int?)a["index"] ?? -1); return null; });
            OnAsync("bookmarks.importFile", async (t, a) => { await System.Windows.Threading.Dispatcher.Yield(); var d = new Microsoft.Win32.OpenFileDialog { Filter = "Bookmark files|*.html;*.htm" }; if (d.ShowDialog(t.Window) != true) return null; return Bookmarks.Merge(null, Bookmarks.ParseHtml(File.ReadAllText(d.FileName))); });
            OnAsync("bookmarks.exportFile", async (t, a) => { await System.Windows.Threading.Dispatcher.Yield(); var d = new Microsoft.Win32.SaveFileDialog { Filter = "Bookmark file|*.html", FileName = "Starzline bookmarks.html" }; if (d.ShowDialog(t.Window) != true) return false; File.WriteAllText(d.FileName, Bookmarks.ToHtml(), new UTF8Encoding(false)); return true; });
            // downloads
            On("downloads", (t, a) => Downloads.All.Where(d => t.Private == d.isPrivate).Take(300).Select(d => new { d.id, name = d.Name, d.url, d.state, d.time, d.canResume, status = MainWindow.DownloadStatus(d), done = d.total > 0 ? (double)d.received / d.total : 0, site = Omnibox.HostOf(d.url) }).ToList());
            On("downloads.do", (t, a) => { Downloads.Do((string)a["id"], (string)a["action"]); return null; });
            On("downloads.clear", (t, a) => { Downloads.ClearFinished(); return null; });
            OnAsync("downloads.folder", async (t, a) => { await System.Windows.Threading.Dispatcher.Yield(); using (var d = new System.Windows.Forms.FolderBrowserDialog { SelectedPath = Downloads.Folder, Description = "Save downloads in" }) { if (d.ShowDialog() == System.Windows.Forms.DialogResult.OK) Settings.Set("downloadPath", d.SelectedPath); } return Downloads.Folder; });
            On("downloads.where", (t, a) => Downloads.Folder);
            // memory
            OnAsync("memory", async (t, a) =>
            {
                var s = await MemoryService.MeasureAsync();
                return new
                {
                    s.total, s.ramTotal, s.ramAvailable, s.time, samples = MemoryService.Samples, processes = s.processes.OrderByDescending(p => p.bytes),
                    tabs = App.AllTabs.Where(x => x.Private == t.Private).Select(x => new { id = x.Id, title = x.DisplayTitle, url = x.Url, host = x.IsInternal ? "Starzline" : Omnibox.HostOf(x.Url), state = x.IsActive ? "active" : x.State.ToString().ToLowerInvariant(), bytes = s.tabs.TryGetValue(x.Id, out var r) ? r.bytes : (long?)null, shared = s.tabs.TryGetValue(x.Id, out var q) && q.shared, before = x.BytesWhenSuspended, busy = x.Core == null ? null : x.BusyReason(), me = x == t }),
                    hidden = App.AllTabs.Count(x => x.Private != t.Private),
                };
            });
            OnAsync("memory.do", async (t, a) =>
            {
                var act = (string)a["action"]; if (act == "suspendAll") return await TabLifecycle.SuspendAllAsync(); var x = App.AllTabs.FirstOrDefault(y => y.Id == (int?)a["id"] && y.Private == t.Private);
                switch (act)
                {
                    case "suspend": if (x == null) return "That tab has been closed"; var why = x.BusyReason(true); return why ?? (await x.SuspendAsync(true) ? null : x.HasUnsentTyping ? "It has text you haven't sent" : "The page didn't respond");
                    case "restore": if (x != null) { await x.EnsureAsync(); TabLifecycle.Wake(); } return null;
                    case "restoreAll": foreach (var y in App.AllTabs.Where(y => y.Core == null && y.Url != "" && y.Private == t.Private).ToList()) await y.EnsureAsync(); TabLifecycle.Wake(); return null;
                    case "close": x?.Window.CloseTab(x); return null;
                    case "show": x?.Window.Activate(x); x?.Window.Activate(); return null;
                }
                return null;
            });
            // privacy
            OnAsync("clear", async (t, a) =>
            {
                var hours = (double?)a["hours"] ?? 0; var from = hours <= 0 ? DateTime.UtcNow.AddYears(-30) : DateTime.UtcNow.AddHours(-hours); var kinds = new HashSet<string>(a["what"].Select(x => (string)x)); CoreWebView2BrowsingDataKinds k = 0;
                if (kinds.Contains("history")) { History.Clear(hours <= 0 ? 0 : new DateTimeOffset(from).ToUnixTimeMilliseconds(), 0); k |= CoreWebView2BrowsingDataKinds.BrowsingHistory; if (hours <= 0) Favicons.Clear(); }
                if (kinds.Contains("downloads")) Downloads.ClearFinished(); if (kinds.Contains("cookies")) k |= CoreWebView2BrowsingDataKinds.AllSite; if (kinds.Contains("cache")) k |= CoreWebView2BrowsingDataKinds.DiskCache | CoreWebView2BrowsingDataKinds.CacheStorage; if (kinds.Contains("passwords")) k |= CoreWebView2BrowsingDataKinds.PasswordAutosave; if (kinds.Contains("autofill")) k |= CoreWebView2BrowsingDataKinds.GeneralAutofill;
                if (k != 0) await t.Core.Profile.ClearBrowsingDataAsync(k, from, DateTime.UtcNow.AddMinutes(1)); return null;
            });
            OnAsync("cookies", async (t, a) => (await t.Core.CookieManager.GetCookiesAsync("")).GroupBy(c => c.Domain.TrimStart('.')).Select(g => new { site = g.Key, count = g.Count() }).OrderBy(g => g.site).ToList());
            OnAsync("cookies.remove", async (t, a) => { foreach (var c in (await t.Core.CookieManager.GetCookiesAsync("")).Where(c => c.Domain.TrimStart('.') == (string)a["site"])) t.Core.CookieManager.DeleteCookie(c); return null; });
            OnAsync("permissions", async (t, a) => (await t.Core.Profile.GetNonDefaultPermissionSettingsAsync()).Where(p => !p.PermissionOrigin.StartsWith("starzline")).Select(p => new { site = Omnibox.HostOf(p.PermissionOrigin), origin = p.PermissionOrigin, kind = (int)p.PermissionKind, name = MainWindow.PermissionName(p.PermissionKind), allowed = p.PermissionState == CoreWebView2PermissionState.Allow }).ToList());
            OnAsync("permissions.reset", async (t, a) => { await t.Core.Profile.SetPermissionStateAsync((CoreWebView2PermissionKind)(int)a["kind"], (string)a["origin"], CoreWebView2PermissionState.Default); return null; });
            On("defaultBrowser", (t, a) => { Shell.OpenUri("ms-settings:defaultapps?registeredAppUser=Starzline"); return null; });
            // keyboard
            On("keys", (t, a) => Core.Commands.All.Select(c => new { c.id, c.name, keys = Core.Commands.KeysFor(c.id), standard = c.keys }));
            On("keys.set", (t, a) =>
            {
                var cid = (string)a["id"]; var keys = (string)a["keys"]; var c = Core.Commands.All.First(x => x.id == cid); if (!System.Text.RegularExpressions.Regex.IsMatch(keys, @"^((Ctrl|Alt|Shift)\+)*\w+$") || !(keys.Contains("Ctrl+") || keys.Contains("Alt+") || System.Text.RegularExpressions.Regex.IsMatch(keys, @"^(Shift\+)?F\d+$") || keys == c.keys)) throw new ArgumentException("Use Ctrl, Alt or a function key");
                var owner = Core.Commands.Owner(keys); if (owner != null && owner != cid) throw new ArgumentException("Already used by “" + (Core.Commands.All.FirstOrDefault(x => x.id == owner).name ?? "switching tabs") + "”"); if (keys == c.keys) Settings.Current.keys.Remove(cid); else Settings.Current.keys[cid] = keys; Settings.Touch("keys"); return null;
            });
            // extensions
            OnAsync("extensions", async (t, a) => (await t.Core.Profile.GetBrowserExtensionsAsync()).Where(x => x.Name != "Starzline Shield" && !x.Name.StartsWith("Microsoft")).Select(x => new { id = x.Id, name = x.Name, on = x.IsEnabled, popup = PopupOf(x.Id) }).ToList());
            OnAsync("extensions.add", async (t, a) =>
            {
                await System.Windows.Threading.Dispatcher.Yield(); using (var d = new System.Windows.Forms.FolderBrowserDialog { Description = "Choose the unpacked extension's folder (the one with manifest.json in it)", ShowNewFolderButton = false })
                {
                    if (d.ShowDialog() != System.Windows.Forms.DialogResult.OK) return false; var mf = Path.Combine(d.SelectedPath, "manifest.json"); if (!File.Exists(mf)) throw new ArgumentException("That folder has no manifest.json in it");
                    CoreWebView2BrowserExtension x; try { x = await t.Core.Profile.AddBrowserExtensionAsync(d.SelectedPath); } catch (Exception ex) { throw new ArgumentException("The extension couldn't be added: " + ex.Message); }
                    var map = ExtMap(); var mj = JObject.Parse(File.ReadAllText(mf)); map[x.Id] = (string)(mj["action"] ?? mj["browser_action"])?["default_popup"] ?? ""; File.WriteAllText(AppPaths.File("extensions.json"), map.ToString()); return true;
                }
            });
            OnAsync("extensions.toggle", async (t, a) => { foreach (var x in await t.Core.Profile.GetBrowserExtensionsAsync()) if (x.Id == (string)a["id"]) await x.EnableAsync((bool)a["on"]); return null; });
            OnAsync("extensions.remove", async (t, a) => { foreach (var x in await t.Core.Profile.GetBrowserExtensionsAsync()) if (x.Id == (string)a["id"]) await x.RemoveAsync(); return null; });
            On("extensions.open", (t, a) => { var p = PopupOf((string)a["id"]); if (!string.IsNullOrEmpty(p)) t.Window.OpenTab("chrome-extension://" + (string)a["id"] + "/" + p.TrimStart('/'), true, t); return null; });
            // moving in from another browser
            OnAsync("import.sources", async (t, a) => await Task.Run(() => BrowserImport.Find().Select(s => new { s.id, s.browser, s.profile, s.firefox }).ToList()));
            OnAsync("import.run", async (t, a) => { var s = (await Task.Run(() => BrowserImport.Find())).FirstOrDefault(x => x.id == (string)a["id"]) ?? throw new ArgumentException("That browser profile is no longer there"); bool W(string k) => a["what"].Any(x => (string)x == k); return BrowserImport.Run(s, W("bookmarks"), W("history"), W("downloads"), W("shortcuts")); });
            On("welcome.done", (t, a) => { Settings.Current.welcomeDone = true; Settings.Touch("welcomeDone"); t.Window.Dispatcher.BeginInvoke((Action)(() => t.Navigate(t.Window.HomeUrl))); return null; });
            // assistant
            On("ai", (t, a) => new { providers = AiClient.Providers.Select(p => new { p.id, p.name, p.url, p.model, p.needsKey }), hasKey = AiClient.HasKey, ready = AiClient.Ready, baseUrl = AiClient.BaseUrl, model = AiClient.Model });
            On("ai.key", (t, a) => { AiClient.SetKey((string)a["key"]); Settings.Touch("aiProvider"); return null; });
            OnAsync("ai.models", async (t, a) => await AiClient.ModelsAsync());
            On("ai.connect", (t, a) => { var w = t.Window; Connect(w); return null; });
        }
        static async void Connect(MainWindow w) { try { await AiClient.ConnectAsync(u => w.OpenTab(u, true)); w.Toast("Orb is connected."); } catch (OperationCanceledException) { } catch (Exception ex) { w.Toast(ex is AiException ? ex.Message : "Couldn't connect. Try again."); } }
        static JObject ExtMap() { try { return JObject.Parse(File.ReadAllText(AppPaths.File("extensions.json"))); } catch { return new JObject(); } }
        static string PopupOf(string id) => (string)ExtMap()[id] ?? "";
        static string Web(string typed) { var r = Omnibox.Resolve(typed); if (r.IsSearch || !Omnibox.IsWebUrl(r.Url)) throw new ArgumentException("That isn't a web address"); return r.Url; }

        /// <summary>Photos are saved at screen size, so a 20-megapixel picture doesn't cost memory on every new tab.</summary>
        static void ShrinkImage(string from, string to)
        {
            using (var f = File.OpenRead(from))
            {
                var d = System.Windows.Media.Imaging.BitmapDecoder.Create(f, System.Windows.Media.Imaging.BitmapCreateOptions.PreservePixelFormat, System.Windows.Media.Imaging.BitmapCacheOption.OnLoad); System.Windows.Media.Imaging.BitmapSource b = d.Frames[0]; var k = Math.Min(1, 2560.0 / Math.Max(b.PixelWidth, b.PixelHeight));
                if (k < 1) b = new System.Windows.Media.Imaging.TransformedBitmap(b, new System.Windows.Media.ScaleTransform(k, k)); var e = new System.Windows.Media.Imaging.JpegBitmapEncoder { QualityLevel = 88 }; e.Frames.Add(System.Windows.Media.Imaging.BitmapFrame.Create(b)); using (var o = File.Create(to)) e.Save(o);
            }
        }
    }
}
