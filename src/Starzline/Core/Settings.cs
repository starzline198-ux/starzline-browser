using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;

namespace Starzline.Core
{
    sealed class Shortcut
    {
        public string id = Guid.NewGuid().ToString("N");
        public string title;
        public string url;
    }

    /// <summary>User preferences. Field names are the JSON names the settings page uses.</summary>
    sealed class SettingsData
    {
        // appearance
        public string theme = "system";            // system | dark | light
        public string accent = "capella";          // see UI/Theme.cs
        public string density = "comfortable";     // comfortable | compact
        public string tabStyle = "floating";       // floating | attached
        public string bookmarkBar = "newtab";      // always | newtab | never
        public bool showHome = true;
        public bool siteTint = true;               // the window frame picks up the colour of the site
        // new tab page
        public string background = "sky";          // sky | plain | dusk | tide | moss | image
        public int backgroundDim = 35;
        public bool showClock = true;
        public bool showRecent = true;
        public bool showBookmarks = false;
        public List<Shortcut> shortcuts = new List<Shortcut>
        {
            new Shortcut { title = "YouTube", url = "https://www.youtube.com/" },
            new Shortcut { title = "Gmail", url = "https://mail.google.com/" },
            new Shortcut { title = "Maps", url = "https://www.google.com/maps" },
            new Shortcut { title = "Drive", url = "https://drive.google.com/" },
            new Shortcut { title = "Wikipedia", url = "https://www.wikipedia.org/" },
        };
        // general
        public string startup = "restore";         // restore | newtab | home
        public string homepage = "";               // empty = new tab page
        public string searchEngine = "google";
        public string customSearchUrl = "";
        public bool suggestions = true;
        // performance
        public bool suspendEnabled = true;
        public int suspendMinutes = 5;
        public bool freezeEnabled = true;
        public string memoryMode = "balanced";     // balanced | maximum
        public bool suspendPinned = false;
        public List<string> neverSuspend = new List<string>();
        // privacy
        public string tracking = "balanced";       // off | basic | balanced | strict
        public bool savePasswords = true;
        public bool autofill = true;
        public bool blockPopups = true;
        public bool shield = true;                 // built-in ad and tracker blocker
        public List<string> shieldOff = new List<string>();
        // downloads
        public string downloadPath = "";
        public bool askDownload = false;
        // shortcuts, only the ones that differ from the defaults
        public Dictionary<string, string> keys = new Dictionary<string, string>();
        // assistant
        public string aiProvider = "openrouter";   // openrouter | freellmapi | ollama | custom
        public string aiBaseUrl = "";
        public string aiModel = "";
        public bool aiButton = true;
        // state
        public bool welcomeDone = false;
        public double[] window = null;             // left, top, width, height, maximized
    }

    static class Settings
    {
        static JsonFile<SettingsData> file;
        public static SettingsData Current => file.Value;
        public static event Action<string> Changed;

        static readonly Dictionary<string, string[]> Choices = new Dictionary<string, string[]>
        {
            ["theme"] = new[] { "system", "dark", "light" },
            ["accent"] = new[] { "capella", "arcturus", "antares", "spica", "rigel", "vega", "sirius" },
            ["density"] = new[] { "comfortable", "compact" },
            ["tabStyle"] = new[] { "floating", "attached" },
            ["bookmarkBar"] = new[] { "always", "newtab", "never" },
            ["background"] = new[] { "sky", "plain", "dusk", "tide", "moss", "image" },
            ["startup"] = new[] { "restore", "newtab", "home" },
            ["searchEngine"] = new[] { "google", "bing", "duckduckgo", "brave", "ecosia", "custom" },
            ["memoryMode"] = new[] { "balanced", "maximum" },
            ["tracking"] = new[] { "off", "basic", "balanced", "strict" },
            ["aiProvider"] = new[] { "openrouter", "freellmapi", "ollama", "custom" },
        };
        static readonly HashSet<string> ReadOnly = new HashSet<string> { "window" };

        public static void Load() => file = new JsonFile<SettingsData>(AppPaths.File("settings.json"));
        public static void Flush() => file.Flush();
        public static void Touch(string key) { file.Changed(); Changed?.Invoke(key); }

        public static JObject ToJson()
        {
            var o = JObject.FromObject(Current);
            o.Remove("window");
            return o;
        }

        /// <summary>Sets one preference from untyped JSON. Throws if the name or value isn't acceptable.</summary>
        public static void Set(string key, JToken value)
        {
            var f = typeof(SettingsData).GetField(key ?? "", BindingFlags.Public | BindingFlags.Instance);
            if (f == null || ReadOnly.Contains(key)) throw new ArgumentException("Unknown setting " + key);
            if (Choices.TryGetValue(key, out var allowed) && !allowed.Contains((string)value)) throw new ArgumentException("Bad value for " + key);
            var v = value.ToObject(f.FieldType) ?? throw new ArgumentException("Bad value for " + key);
            if (key == "suspendMinutes") v = Math.Max(1, Math.Min(240, (int)v));
            if (key == "backgroundDim") v = Math.Max(0, Math.Min(80, (int)v));
            if (key == "homepage" && (string)v != "") v = Omnibox.Resolve((string)v).Url;
            if (key == "shortcuts")
                foreach (var s in (List<Shortcut>)v)
                    if (!Omnibox.IsWebUrl(s.url)) throw new ArgumentException("Shortcut needs a web address");
            f.SetValue(Current, v);
            Touch(key);
        }
    }

    static class SearchEngines
    {
        public static readonly Dictionary<string, (string Name, string Url)> All = new Dictionary<string, (string, string)>
        {
            ["google"] = ("Google", "https://www.google.com/search?q="),
            ["bing"] = ("Bing", "https://www.bing.com/search?q="),
            ["duckduckgo"] = ("DuckDuckGo", "https://duckduckgo.com/?q="),
            ["brave"] = ("Brave Search", "https://search.brave.com/search?q="),
            ["ecosia"] = ("Ecosia", "https://www.ecosia.org/search?q="),
        };
        public static string Name => All.TryGetValue(Settings.Current.searchEngine, out var e) ? e.Name : "your search engine";
        public static string UrlFor(string query)
        {
            var s = Settings.Current;
            var q = Uri.EscapeDataString(query).Replace("%20", "+");
            if (s.searchEngine == "custom" && s.customSearchUrl.Contains("%s") && Omnibox.IsWebUrl(s.customSearchUrl.Replace("%s", "x")))
                return s.customSearchUrl.Replace("%s", q);
            return (All.TryGetValue(s.searchEngine, out var e) ? e.Url : All["google"].Url) + q;
        }
    }
}
