using System;
using System.Collections.Generic;
using System.Linq;

namespace Starzline.Core
{
    sealed class HistoryEntry { public long id; public string url; public string title; public long time; public long visits; }

    /// <summary>Browsing history in SQLite. Times are Unix milliseconds.</summary>
    static class History
    {
        static Sqlite db;
        public static long Now => DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();

        public static void Open()
        {
            var path = AppPaths.File("history.db");
            try { Init(path); }
            catch (Exception ex)
            {
                // a damaged history file must not stop the browser from starting
                Log.Error("Opening history", ex); db?.Dispose();
                try { System.IO.File.Move(path, path + ".damaged-" + Now); } catch { }
                Init(path);
            }
        }

        static void Init(string path)
        {
            db = new Sqlite(path);
            foreach (var sql in new[] {
                "PRAGMA journal_mode=WAL", "PRAGMA synchronous=NORMAL", "PRAGMA cache_size=-512", "PRAGMA secure_delete=ON",
                "CREATE TABLE IF NOT EXISTS urls(id INTEGER PRIMARY KEY, url TEXT UNIQUE NOT NULL, title TEXT NOT NULL DEFAULT '', visits INTEGER NOT NULL DEFAULT 0, typed INTEGER NOT NULL DEFAULT 0, last INTEGER NOT NULL)",
                "CREATE TABLE IF NOT EXISTS visits(id INTEGER PRIMARY KEY, url_id INTEGER NOT NULL, time INTEGER NOT NULL, UNIQUE(url_id, time))",
                "CREATE INDEX IF NOT EXISTS visits_time ON visits(time)",
                "CREATE INDEX IF NOT EXISTS urls_last ON urls(last)" }) db.Run(sql);
        }

        public static void Close() { db?.Dispose(); db = null; }

        public static bool Recordable(string url) => Omnibox.IsWebUrl(url) && url.Length < 4096;

        public static void Add(string url, string title, bool typed)
        {
            if (!Recordable(url)) return;
            var now = Now;
            db.Run("INSERT INTO urls(url,title,visits,typed,last) VALUES(?1,?2,1,?3,?4) ON CONFLICT(url) DO UPDATE SET visits=visits+1, typed=typed+?3, last=?4, title=CASE WHEN ?2='' THEN title ELSE ?2 END", url, title ?? "", typed ? 1 : 0, now);
            db.Run("INSERT OR IGNORE INTO visits(url_id,time) SELECT id,?2 FROM urls WHERE url=?1", url, now);
        }

        public static void SetTitle(string url, string title)
        {
            if (!string.IsNullOrEmpty(title) && Recordable(url)) db.Run("UPDATE urls SET title=?2 WHERE url=?1", url, title);
        }

        static string Like(string s) => "%" + s.Replace("\\", "\\\\").Replace("%", "\\%").Replace("_", "\\_") + "%";
        static (string where, List<object> args) Words(string text, int from)
        {
            var args = new List<object>();
            var words = (text ?? "").Split(new[] { ' ' }, StringSplitOptions.RemoveEmptyEntries).Take(6).ToList();
            var w = string.Join("", words.Select(x => { args.Add(Like(x)); var n = from + args.Count; return $" AND (u.url LIKE ?{n} ESCAPE '\\' OR u.title LIKE ?{n} ESCAPE '\\')"; }));
            return (w, args);
        }

        /// <summary>Visits, newest first. from/to bound the visit time.</summary>
        public static List<HistoryEntry> Search(string text, long from, long to, int limit, int offset)
        {
            var (w, a) = Words(text, 4);
            return db.Query("SELECT v.id,u.url,u.title,v.time,u.visits FROM visits v JOIN urls u ON u.id=v.url_id WHERE v.time>=?1 AND v.time<?2" + w + " ORDER BY v.time DESC LIMIT ?3 OFFSET ?4",
                r => new HistoryEntry { id = r.Int(0), url = r.Str(1), title = r.Str(2), time = r.Int(3), visits = r.Int(4) },
                new object[] { from, to <= 0 ? long.MaxValue : to, limit, offset }.Concat(a).ToArray());
        }

        /// <summary>Best matches for the address bar: often visited, recently visited, and typed addresses first.</summary>
        public static List<HistoryEntry> Suggest(string text, int limit)
        {
            var (w, a) = Words(text, 2);
            return db.Query("SELECT u.id,u.url,u.title,u.last,u.visits FROM urls u WHERE 1" + w + " ORDER BY (u.typed*4+min(u.visits,40))*100.0/(1+(?1-u.last)/86400000.0/7) DESC LIMIT ?2",
                r => new HistoryEntry { id = r.Int(0), url = r.Str(1), title = r.Str(2), time = r.Int(3), visits = r.Int(4) },
                new object[] { Now, limit }.Concat(a).ToArray());
        }

        public static List<HistoryEntry> Recent(int limit) => db.Query(
            "SELECT id,url,title,last,visits FROM urls WHERE title<>'' ORDER BY last DESC LIMIT ?1",
            r => new HistoryEntry { id = r.Int(0), url = r.Str(1), title = r.Str(2), time = r.Int(3), visits = r.Int(4) }, limit);

        public static List<HistoryEntry> Top(int limit) => db.Query(
            "SELECT id,url,title,last,visits FROM urls ORDER BY visits DESC, last DESC LIMIT ?1",
            r => new HistoryEntry { id = r.Int(0), url = r.Str(1), title = r.Str(2), time = r.Int(3), visits = r.Int(4) }, limit);

        const string Tidy1 = "DELETE FROM urls WHERE id NOT IN (SELECT url_id FROM visits)";
        public static void DeleteVisit(long id) { db.Run("DELETE FROM visits WHERE id=?1", id); db.Run(Tidy1); }
        public static void DeleteUrl(string url) { db.Run("DELETE FROM visits WHERE url_id IN (SELECT id FROM urls WHERE url=?1)", url); db.Run("DELETE FROM urls WHERE url=?1", url); }
        public static void Clear(long from, long to)
        {
            db.Run("DELETE FROM visits WHERE time>=?1 AND time<?2", from, to <= 0 ? long.MaxValue : to);
            db.Run(Tidy1); db.Run("PRAGMA wal_checkpoint(TRUNCATE)");
        }

        /// <summary>Adds visits from another browser. Safe to run twice: the same visit is only stored once.</summary>
        public static int Import(IEnumerable<HistoryEntry> visits)
        {
            var list = visits.Where(v => Recordable(v.url) && v.time > 0).ToList();
            db.RunMany("INSERT INTO urls(url,title,visits,last) VALUES(?1,?2,0,?3) ON CONFLICT(url) DO UPDATE SET last=max(last,?3), title=CASE WHEN title='' THEN ?2 ELSE title END", list.Select(v => new object[] { v.url, v.title ?? "", v.time }));
            var n = db.RunMany("INSERT OR IGNORE INTO visits(url_id,time) SELECT id,?2 FROM urls WHERE url=?1", list.Select(v => new object[] { v.url, v.time }));
            db.Run("UPDATE urls SET visits=(SELECT count(*) FROM visits WHERE url_id=urls.id)");
            return n;
        }
    }
}
