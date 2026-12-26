using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Net;
using System.Text.RegularExpressions;

namespace Starzline.Core
{
    struct OmniResult
    {
        public string Url;
        public bool IsSearch;
        /// <summary>True when we guessed https, so a site that only speaks http can be retried.</summary>
        public bool GuessedScheme;
    }

    /// <summary>Decides whether what someone typed is an address or a search.</summary>
    static class Omnibox
    {
        static readonly HashSet<string> Tlds = LoadTlds();
        static readonly Regex Label = new Regex(@"^[\p{L}\p{N}_]([\p{L}\p{N}_-]*[\p{L}\p{N}_])?$");

        static HashSet<string> LoadTlds()
        {
            using (var s = typeof(Omnibox).Assembly.GetManifestResourceStream("tlds.txt"))
            using (var r = new StreamReader(s))
                return new HashSet<string>(r.ReadToEnd().Split(new[] { '\n', '\r' }, StringSplitOptions.RemoveEmptyEntries));
        }

        public static bool IsWebUrl(string url) =>
            Uri.TryCreate(url, UriKind.Absolute, out var u) && (u.Scheme == "http" || u.Scheme == "https");

        public static OmniResult Resolve(string input, bool addDotCom = false)
        {
            var t = (input ?? "").Trim();
            if (t.Length == 0) return new OmniResult { Url = "starzline://newtab/" };

            if (addDotCom && Regex.IsMatch(t, @"^[\p{L}\p{N}-]+$"))
                return new OmniResult { Url = "https://www." + t.ToLowerInvariant() + ".com/", GuessedScheme = true };

            var m = Regex.Match(t, @"^([a-zA-Z][a-zA-Z0-9+.-]*):(.*)$", RegexOptions.Singleline);
            if (m.Success)
            {
                var scheme = m.Groups[1].Value.ToLowerInvariant();
                if ((scheme == "http" || scheme == "https") && Uri.TryCreate(t, UriKind.Absolute, out var web) && web.Host.Length > 0)
                    return new OmniResult { Url = web.AbsoluteUri };
                if ((scheme == "file" || scheme == "starzline" || scheme == "chrome-extension" || scheme == "view-source") && Uri.TryCreate(t, UriKind.Absolute, out var other))
                    return new OmniResult { Url = scheme == "view-source" ? t : other.AbsoluteUri };
                if (t.Equals("about:blank", StringComparison.OrdinalIgnoreCase)) return new OmniResult { Url = "about:blank" };
                // anything else with a colon (javascript:, "define: word", "note: x") is a search unless it is host:port, below
            }
            if (Regex.IsMatch(t, @"^[a-zA-Z]:\\")) return new OmniResult { Url = new Uri(t).AbsoluteUri };

            if (LooksLikeHost(t, out var local))
            {
                var url = (local ? "http://" : "https://") + t;
                if (Uri.TryCreate(url, UriKind.Absolute, out var u)) return new OmniResult { Url = u.AbsoluteUri, GuessedScheme = !local };
            }
            return new OmniResult { Url = SearchEngines.UrlFor(t), IsSearch = true };
        }

        static bool LooksLikeHost(string t, out bool local)
        {
            local = false;
            var end = t.IndexOfAny(new[] { '/', '?', '#' });
            var authority = end < 0 ? t : t.Substring(0, end);
            if (authority.Any(char.IsWhiteSpace) || authority.Contains("@")) return false;
            if (authority.StartsWith("[") && authority.Contains("]")) { local = true; return true; }
            var host = authority; var hasPort = false;
            var colon = authority.LastIndexOf(':');
            if (colon > 0)
            {
                if (!int.TryParse(authority.Substring(colon + 1), out var port) || port < 1 || port > 65535) return false;
                host = authority.Substring(0, colon); hasPort = true;
            }
            host = host.TrimEnd('.').ToLowerInvariant();
            if (host == "localhost" || host.EndsWith(".localhost")) { local = true; return true; }
            if (Regex.IsMatch(host, @"^\d{1,3}(\.\d{1,3}){3}$")) { local = IPAddress.TryParse(host, out _); return local; }
            var labels = host.Split('.');
            if (!labels.All(l => l.Length <= 63 && Label.IsMatch(l))) return false;
            if (labels.Length == 1) { local = hasPort; return hasPort; }
            var tld = labels.Last();
            if (tld == "local" || tld == "lan" || tld == "test" || tld == "internal") { local = true; return true; }
            return Tlds.Contains(tld) || tld.Any(c => c > 127);
        }

        /// <summary>The short form shown while the address bar isn't being edited.</summary>
        public static string Display(string url)
        {
            if (string.IsNullOrEmpty(url) || url == "about:blank" || url.StartsWith("starzline://newtab") || url.StartsWith("starzline://private")) return "";
            if (!Uri.TryCreate(url, UriKind.Absolute, out var u)) return url;
            if (u.Scheme == "starzline") return "starzline://" + u.Host;
            if (u.Scheme != "http" && u.Scheme != "https") return url;
            var s = HostOf(url) + (u.IsDefaultPort ? "" : ":" + u.Port);
            var rest = u.PathAndQuery + u.Fragment;
            return rest == "/" ? s : s + rest;
        }

        public static string HostOf(string url)
        {
            if (!Uri.TryCreate(url, UriKind.Absolute, out var u)) return "";
            var h = u.Host;
            return h.StartsWith("www.") && h.Length > 4 ? h.Substring(4) : h;
        }
    }
}
