using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using Newtonsoft.Json.Linq;
using Starzline.Core;

namespace Starzline.Import
{
    sealed class ImportSource { public string id, browser, profile, dir; public bool firefox; }
    sealed class ImportResult { public int bookmarks, history, downloads, shortcuts; public List<string> problems = new List<string>(); }

    /// <summary>
    /// Brings bookmarks, history, the download list and favourite sites from other browsers.
    /// Saved passwords and sign-ins are deliberately not touched: browsers lock them to themselves,
    /// and getting round that lock is what password-stealing malware does.
    /// </summary>
    static class BrowserImport
    {
        public static List<ImportSource> Find(string localRoot = null, string roamingRoot = null)
        {
            var local = localRoot ?? Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
            var roaming = roamingRoot ?? Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData);
            var found = new List<ImportSource>();
            void Chromium(string name, string dir)
            {
                if (!Directory.Exists(dir)) return;
                JToken names = null; try { names = JObject.Parse(ReadShared(Path.Combine(dir, "Local State")))["profile"]?["info_cache"]; } catch { }
                foreach (var p in new[] { dir }.Concat(Directory.GetDirectories(dir)))
                    if (File.Exists(Path.Combine(p, "History")) || File.Exists(Path.Combine(p, "Bookmarks")))
                    {
                        var key = Path.GetFileName(p); if (key == "System Profile" || key == "Guest Profile") continue;
                        found.Add(new ImportSource { browser = name, dir = p, profile = (string)names?[key]?["name"] ?? (p == dir || key == "Default" ? "" : key), id = name + "|" + key });
                    }
            }
            Chromium("Google Chrome", Path.Combine(local, @"Google\Chrome\User Data"));
            Chromium("Microsoft Edge", Path.Combine(local, @"Microsoft\Edge\User Data"));
            Chromium("Brave", Path.Combine(local, @"BraveSoftware\Brave-Browser\User Data"));
            Chromium("Opera", Path.Combine(roaming, @"Opera Software\Opera Stable"));
            Chromium("Opera GX", Path.Combine(roaming, @"Opera Software\Opera GX Stable"));
            Chromium("Vivaldi", Path.Combine(local, @"Vivaldi\User Data"));
            Chromium("Chromium", Path.Combine(local, @"Chromium\User Data"));
            void Gecko(string name, string dir)
            {
                var root = Path.Combine(dir, "Profiles"); if (!Directory.Exists(root)) return;
                foreach (var p in Directory.GetDirectories(root))
                    if (File.Exists(Path.Combine(p, "places.sqlite")) && new FileInfo(Path.Combine(p, "places.sqlite")).Length > 0)
                        found.Add(new ImportSource { browser = name, dir = p, firefox = true, profile = Regex.Replace(Path.GetFileName(p), @"^[^.]+\.", ""), id = name + "|" + Path.GetFileName(p) });
            }
            Gecko("Firefox", Path.Combine(roaming, @"Mozilla\Firefox"));
            Gecko("Zen", Path.Combine(roaming, "zen"));
            return found;
        }

        static string ReadShared(string path)
        {
            using (var f = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete)) using (var r = new StreamReader(f)) return r.ReadToEnd();
        }

        /// <summary>Works on a temporary copy, so the other browser can stay open and its files are never changed.</summary>
        static T WithCopy<T>(string db, Func<Sqlite, T> use)
        {
            var tmp = Path.Combine(AppPaths.Data, "import-" + Guid.NewGuid().ToString("N")); Directory.CreateDirectory(tmp);
            try
            {
                var dst = Path.Combine(tmp, "db");
                foreach (var ext in new[] { "", "-wal", "-journal" })
                    if (File.Exists(db + ext)) using (var i = new FileStream(db + ext, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete)) using (var o = File.Create(dst + ext)) i.CopyTo(o);
                using (var q = new Sqlite(dst)) return use(q);
            }
            finally { try { Directory.Delete(tmp, true); } catch { } }
        }

        const long Epoch1601 = 11644473600000;
        static long ChromeTime(long t) => t / 1000 - Epoch1601;

        public static ImportResult Run(ImportSource s, bool bookmarks, bool history, bool downloads, bool shortcuts)
        {
            var r = new ImportResult();
            void Try(string what, Action a) { try { a(); } catch (Exception ex) { Log.Error("Import " + what, ex); r.problems.Add("Couldn't read the " + what + (ex is IOException ? ". Close " + s.browser + " and try again." : ".")); } }
            if (s.firefox)
            {
                var places = Path.Combine(s.dir, "places.sqlite");
                if (bookmarks) Try("bookmarks", () => r.bookmarks = WithCopy(places, q => FirefoxBookmarks(q)));
                if (history) Try("history", () => r.history = WithCopy(places, q => History.Import(q.Query(
                    "SELECT p.url,p.title,v.visit_date FROM moz_historyvisits v JOIN moz_places p ON p.id=v.place_id WHERE p.hidden=0", x => new HistoryEntry { url = x.Str(0), title = x.Str(1), time = x.Int(2) / 1000 }))));
            }
            else
            {
                var hist = Path.Combine(s.dir, "History"); var marks = Path.Combine(s.dir, "Bookmarks");
                if (bookmarks && File.Exists(marks)) Try("bookmarks", () =>
                {
                    var roots = JObject.Parse(ReadShared(marks))["roots"]; var other = Convert(roots["other"]) ?? Bookmark.Folder("");
                    var synced = Convert(roots["synced"]); if (synced != null && synced.children.Count > 0) other.children.Add(synced);
                    r.bookmarks = Bookmarks.Merge(Convert(roots["bookmark_bar"]), other);
                });
                if (history && File.Exists(hist)) Try("history", () => r.history = WithCopy(hist, q => History.Import(q.Query(
                    // 3 and 4 are frames inside pages, not places someone went
                    "SELECT u.url,u.title,v.visit_time FROM visits v JOIN urls u ON u.id=v.url WHERE u.hidden=0 AND (v.transition&255) NOT IN (3,4)", x => new HistoryEntry { url = x.Str(0), title = x.Str(1), time = ChromeTime(x.Int(2)) }))));
                if (downloads && File.Exists(hist)) Try("downloads", () => r.downloads = Downloads.Import(WithCopy(hist, q => q.Query(
                    "SELECT target_path,tab_url,total_bytes,start_time FROM downloads WHERE state=1 AND target_path<>'' ORDER BY start_time DESC LIMIT 300",
                    x => new DownloadItem { path = x.Str(0), url = x.Str(1), total = x.Int(2), received = x.Int(2), time = ChromeTime(x.Int(3)), state = "done" }))));
            }
            if (shortcuts) Try("favourite sites", () => r.shortcuts = TopSites());
            return r;
        }

        static Bookmark Convert(JToken n)
        {
            if (n == null || n.Type != JTokenType.Object) return null;
            if ((string)n["type"] == "url") return new Bookmark { title = (string)n["name"] ?? "", url = (string)n["url"] };
            var f = Bookmark.Folder((string)n["name"] ?? ""); foreach (var c in n["children"] ?? new JArray()) { var b = Convert(c); if (b != null) f.children.Add(b); }
            return f;
        }

        static int FirefoxBookmarks(Sqlite q)
        {
            var rows = q.Query("SELECT b.id,b.parent,b.type,b.title,p.url,b.guid FROM moz_bookmarks b LEFT JOIN moz_places p ON p.id=b.fk ORDER BY b.parent,b.position",
                x => (id: x.Int(0), parent: x.Int(1), type: x.Int(2), title: x.Str(3), url: x.Str(4), guid: x.Str(5)));
            Bookmark Build(long id, string title)
            {
                var f = Bookmark.Folder(title);
                foreach (var c in rows.Where(z => z.parent == id)) if (c.type == 2) f.children.Add(Build(c.id, c.title)); else if (c.type == 1) f.children.Add(new Bookmark { title = c.title, url = c.url });
                return f;
            }
            long Id(string guid) => rows.Where(z => z.guid == guid).Select(z => z.id).DefaultIfEmpty(-1).First();
            var other = Build(Id("unfiled_____"), ""); other.children.AddRange(Build(Id("menu________"), "").children);
            return Bookmarks.Merge(Build(Id("toolbar_____"), ""), other);
        }

        /// <summary>Puts the most visited sites on the new tab page, one per site, after any the person already has.</summary>
        static int TopSites()
        {
            var set = Settings.Current; var have = new HashSet<string>(set.shortcuts.Select(x => Omnibox.HostOf(x.url))); var n = 0;
            foreach (var h in History.Top(300))
            {
                if (set.shortcuts.Count >= 10) break;
                var host = Omnibox.HostOf(h.url); var u = new Uri(h.url); if (host.StartsWith("accounts.") || host == "localhost" || u.HostNameType != UriHostNameType.Dns || !have.Add(host)) continue;
                var name = host.Split('.')[0]; set.shortcuts.Add(new Shortcut { title = char.ToUpper(name[0]) + name.Substring(1), url = u.GetLeftPart(UriPartial.Authority) + "/" }); n++;
            }
            if (n > 0) Settings.Touch("shortcuts"); return n;
        }
    }
}
