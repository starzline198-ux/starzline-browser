using System;
using System.Collections.Generic;
using System.Linq;
using System.Net.Http;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Newtonsoft.Json.Linq;

namespace Starzline.Core
{
    sealed class Suggestion
    {
        public string Kind;    // go | search | history | bookmark | tab
        public string Text, Detail, Url; public int TabId; public bool FromHistory;
    }

    static class Suggest
    {
        static readonly Lazy<HttpClient> http = new Lazy<HttpClient>(() => new HttpClient { Timeout = TimeSpan.FromSeconds(3) });

        /// <summary>Instant results from this PC.</summary>
        public static List<Suggestion> Local(string text, IEnumerable<(int id, string title, string url)> tabs)
        {
            var list = new List<Suggestion>(); var seen = new HashSet<string>(); var r = Omnibox.Resolve(text);
            list.Add(r.IsSearch ? new Suggestion { Kind = "search", Text = text.Trim(), Detail = "Search " + SearchEngines.Name, Url = r.Url } : new Suggestion { Kind = "go", Text = text.Trim(), Detail = "Go to address", Url = r.Url });
            seen.Add(r.Url);
            foreach (var t in tabs.Where(t => Has(t.title, text) || Has(t.url, text)).Take(2))
                if (seen.Add(t.url)) list.Add(new Suggestion { Kind = "tab", Text = t.title, Detail = "Switch to this tab", Url = t.url, TabId = t.id });
            foreach (var b in Bookmarks.Search(text, 3)) if (seen.Add(b.url)) list.Add(new Suggestion { Kind = "bookmark", Text = b.title, Detail = Omnibox.Display(b.url), Url = b.url });
            foreach (var h in History.Suggest(text, 5)) if (seen.Add(h.url)) list.Add(new Suggestion { Kind = "history", Text = h.title == "" ? Omnibox.Display(h.url) : h.title, Detail = Omnibox.Display(h.url), Url = h.url, FromHistory = true });
            return list;
        }
        static bool Has(string s, string q) => (s ?? "").IndexOf(q.Trim(), StringComparison.OrdinalIgnoreCase) >= 0;

        /// <summary>Google's suggestions. Sends what's typed to Google, so it is off in private windows and can be turned off.</summary>
        public static async Task<List<string>> OnlineAsync(string text, CancellationToken stop)
        {
            var res = await http.Value.GetAsync("https://suggestqueries.google.com/complete/search?client=firefox&ie=utf-8&oe=utf-8&q=" + Uri.EscapeDataString(text), stop);
            if (!res.IsSuccessStatusCode) return new List<string>();
            var j = JArray.Parse(Encoding.UTF8.GetString(await res.Content.ReadAsByteArrayAsync()));
            return j[1].Select(x => (string)x).Where(x => !string.IsNullOrWhiteSpace(x)).Take(6).ToList();
        }
        /// <summary>Only plain words are sent, never something that looks like an address or could be a secret link.</summary>
        public static bool MaySend(string text) => Settings.Current.suggestions && text.Length < 120 && !text.Contains("://") && !text.Contains("@") && Omnibox.Resolve(text).IsSearch;
    }
}
