using System;
using System.Collections.Generic;
using System.Linq;
using System.Net;
using System.Text;
using System.Text.RegularExpressions;
using Newtonsoft.Json;

namespace Starzline.Core
{
    sealed class Bookmark
    {
        public string id = Guid.NewGuid().ToString("N");
        public string title = "";
        [JsonProperty(NullValueHandling = NullValueHandling.Ignore)] public string url;       // null for a folder
        [JsonProperty(NullValueHandling = NullValueHandling.Ignore)] public List<Bookmark> children;
        public long added = History.Now;
        [JsonIgnore] public bool IsFolder => children != null;
        public static Bookmark Folder(string title, string id = null) => new Bookmark { title = title, children = new List<Bookmark>(), id = id ?? Guid.NewGuid().ToString("N") };
    }

    sealed class BookmarkData
    {
        public Bookmark bar = Bookmark.Folder("Bookmarks bar", "bar");
        public Bookmark other = Bookmark.Folder("Other bookmarks", "other");
    }

    static class Bookmarks
    {
        static JsonFile<BookmarkData> file;
        public static event Action Changed;
        public static BookmarkData Root => file.Value;
        static IEnumerable<Bookmark> Roots => new[] { Root.bar, Root.other };

        public static void Load() => file = new JsonFile<BookmarkData>(AppPaths.File("bookmarks.json"));
        public static void Flush() => file.Flush();
        static void Touch() { file.Changed(); Changed?.Invoke(); }

        static IEnumerable<Bookmark> Walk(Bookmark b) => b.children == null ? new[] { b } : new[] { b }.Concat(b.children.SelectMany(Walk));
        public static IEnumerable<Bookmark> All => Roots.SelectMany(Walk).Where(b => !b.IsFolder);
        public static IEnumerable<Bookmark> Folders => Roots.SelectMany(Walk).Where(b => b.IsFolder);
        public static Bookmark Find(string id) => Roots.SelectMany(Walk).FirstOrDefault(b => b.id == id);
        public static Bookmark ByUrl(string url) => All.FirstOrDefault(b => b.url == url);
        public static Bookmark ParentOf(string id) => Folders.FirstOrDefault(f => f.children.Any(c => c.id == id));

        public static Bookmark Add(string title, string url, string folder = "bar")
        {
            if (url != null && !Omnibox.IsWebUrl(url) && !url.StartsWith("file:")) throw new ArgumentException("Only web addresses can be bookmarked");
            var b = url == null ? Bookmark.Folder(title) : new Bookmark { title = title, url = url };
            (FolderOr(folder)).children.Add(b); Touch(); return b;
        }
        static Bookmark FolderOr(string id) { var f = Find(id ?? "bar"); return f != null && f.IsFolder ? f : Root.bar; }

        public static void Remove(string id) { var p = ParentOf(id); if (p == null) return; p.children.RemoveAll(c => c.id == id); Touch(); }

        public static void Edit(string id, string title, string url)
        {
            var b = Find(id); if (b == null || ParentOf(id) == null) return;
            if (!b.IsFolder && url != null) { if (!Omnibox.IsWebUrl(url)) throw new ArgumentException("Enter a full web address"); b.url = url; }
            if (title != null) b.title = title; Touch();
        }

        public static void Move(string id, string folder, int index)
        {
            var b = Find(id); var from = ParentOf(id); var to = Find(folder);
            if (b == null || from == null || to == null || !to.IsFolder || Walk(b).Any(x => x.id == folder)) return;
            var old = from.children.IndexOf(b); from.children.RemoveAt(old);
            if (from == to && index > old) index--;
            to.children.Insert(index < 0 ? to.children.Count : Math.Min(index, to.children.Count), b); Touch();
        }

        public static List<Bookmark> Search(string text, int limit)
        {
            var words = (text ?? "").Split(new[] { ' ' }, StringSplitOptions.RemoveEmptyEntries);
            return All.Where(b => words.All(w => b.title.IndexOf(w, StringComparison.OrdinalIgnoreCase) >= 0 || b.url.IndexOf(w, StringComparison.OrdinalIgnoreCase) >= 0)).Take(limit).ToList();
        }

        /// <summary>Merges folders from another browser, skipping addresses already bookmarked. Returns how many were added.</summary>
        public static int Merge(Bookmark bar, Bookmark other)
        {
            var known = new HashSet<string>(All.Select(b => b.url)); var n = 0;
            void Into(Bookmark dst, Bookmark src)
            {
                foreach (var c in src.children)
                {
                    if (c.IsFolder)
                    {
                        var f = dst.children.FirstOrDefault(x => x.IsFolder && x.title == c.title);
                        var fresh = f == null; if (fresh) f = Bookmark.Folder(c.title);
                        Into(f, c);
                        if (fresh && f.children.Count > 0) dst.children.Add(f);
                    }
                    else if (Omnibox.IsWebUrl(c.url) && known.Add(c.url)) { dst.children.Add(c); n++; }
                }
            }
            if (bar != null) Into(Root.bar, bar);
            if (other != null) Into(Root.other, other);
            Touch(); return n;
        }

        /// <summary>Reads the HTML bookmark file every browser can export.</summary>
        public static Bookmark ParseHtml(string html)
        {
            var root = Bookmark.Folder("Imported"); var stack = new Stack<Bookmark>(); stack.Push(root); Bookmark pending = null;
            foreach (Match m in Regex.Matches(html, @"<H3[^>]*>(.*?)</H3>|<A[^>]*?HREF=""([^""]*)""[^>]*>(.*?)</A>|<DL|</DL", RegexOptions.IgnoreCase | RegexOptions.Singleline))
            {
                if (m.Groups[1].Success) { pending = Bookmark.Folder(WebUtility.HtmlDecode(m.Groups[1].Value)); stack.Peek().children.Add(pending); }
                else if (m.Groups[2].Success) stack.Peek().children.Add(new Bookmark { url = WebUtility.HtmlDecode(m.Groups[2].Value), title = WebUtility.HtmlDecode(Regex.Replace(m.Groups[3].Value, "<[^>]+>", "")) });
                else if (m.Value.StartsWith("</")) { if (stack.Count > 1) stack.Pop(); }
                else { stack.Push(pending ?? stack.Peek()); pending = null; }
            }
            return root;
        }

        public static string ToHtml()
        {
            var sb = new StringBuilder("<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n");
            void Write(Bookmark b)
            {
                if (b.IsFolder) { sb.Append("<DT><H3>").Append(WebUtility.HtmlEncode(b.title)).Append("</H3>\n<DL><p>\n"); b.children.ForEach(Write); sb.Append("</DL><p>\n"); }
                else sb.Append("<DT><A HREF=\"").Append(WebUtility.HtmlEncode(b.url)).Append("\">").Append(WebUtility.HtmlEncode(b.title)).Append("</A>\n");
            }
            Write(Root.bar); Write(Root.other); return sb.Append("</DL><p>\n").ToString();
        }
    }
}
