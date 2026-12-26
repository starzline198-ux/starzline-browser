using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Net;
using System.Text;
using Microsoft.Web.WebView2.Core;
using Starzline.Core;
using Starzline.UI;

namespace Starzline.Engine
{
    /// <summary>Serves starzline:// pages from inside the program. Nothing here is reachable from a website.</summary>
    static class InternalPages
    {
        static readonly Dictionary<string, string> Pages = new Dictionary<string, string>
        {
            ["newtab"] = "New tab", ["private"] = "Private window", ["settings"] = "Settings", ["history"] = "History", ["bookmarks"] = "Bookmarks",
            ["downloads"] = "Downloads", ["memory"] = "Memory manager", ["extensions"] = "Extensions", ["welcome"] = "Welcome to Starzline",
        };
        // Only our own files run. Style attributes are needed for positions and sizes set from script.
        const string Csp = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'none'; form-action 'none'; frame-ancestors 'none'; base-uri 'none'";

        public static void Serve(BrowserTab tab, CoreWebView2WebResourceRequestedEventArgs e)
        {
            var env = BrowserEngine.Env; if (env == null) return;
            CoreWebView2WebResourceResponse Reply(byte[] body, string type, int code = 200, string extra = "") => env.CreateWebResourceResponse(
                body == null ? null : new MemoryStream(body), code, code == 200 ? "OK" : "Not found",
                "Content-Type: " + type + "\r\nContent-Security-Policy: " + Csp + "\r\nX-Content-Type-Options: nosniff\r\nCache-Control: " + (extra == "" ? "no-store" : extra));
            try
            {
                var u = new Uri(e.Request.Uri); var isPage = u.AbsolutePath == "/" || u.AbsolutePath == "";
                // files are only handed to our own pages, so a site can't ask for icons to learn where you've been
                if (!isPage && !tab.Core.Source.StartsWith("starzline://")) { e.Response = Reply(null, "text/plain", 404); return; }
                if (!Pages.TryGetValue(u.Host, out var title)) { e.Response = Reply(Encoding.UTF8.GetBytes("There's no Starzline page with that name."), "text/plain", 404); return; }
                if (isPage)
                {
                    if (u.Host == "newtab" && tab.Private) { u = new Uri("starzline://private/"); title = Pages["private"]; }
                    e.Response = Reply(Encoding.UTF8.GetBytes(Html(u.Host, title, tab.Private)), "text/html; charset=utf-8"); return;
                }
                switch (u.AbsolutePath)
                {
                    case "/favicon":
                        var icon = Favicons.Bytes(WebUtility.UrlDecode(u.Query.Length > 3 ? u.Query.Substring(3) : ""));
                        e.Response = icon == null ? Reply(null, "image/png", 404) : Reply(icon, "image/png"); return;
                    case "/background":
                        var f = AppPaths.File("background.img");
                        e.Response = File.Exists(f) ? Reply(File.ReadAllBytes(f), "image/jpeg") : Reply(null, "image/jpeg", 404); return;
                }
                using (var s = typeof(InternalPages).Assembly.GetManifestResourceStream("web" + u.AbsolutePath))
                {
                    if (s == null) { e.Response = Reply(null, "text/plain", 404); return; }
                    var m = new MemoryStream(); s.CopyTo(m); var p = u.AbsolutePath;
                    e.Response = Reply(m.ToArray(), p.EndsWith(".js") ? "text/javascript; charset=utf-8" : p.EndsWith(".css") ? "text/css; charset=utf-8" : p.EndsWith(".svg") ? "image/svg+xml" : "image/png");
                }
            }
            catch (Exception ex) { Log.Error("Internal page", ex); e.Response = Reply(null, "text/plain", 404); }
        }

        static string Html(string page, string title, bool isPrivate)
        {
            var script = page == "private" ? "newtab" : page;
            return $"<!DOCTYPE html><html lang=\"en\" data-theme=\"{(isPrivate || Theme.IsDark ? "dark" : "light")}\" data-private=\"{(isPrivate ? "1" : "0")}\" data-density=\"{Settings.Current.density}\" style=\"--accent:{Theme.AccentHex(isPrivate)};--on-accent:{Theme.OnAccentHex(isPrivate)};--accent-text:{Theme.AccentTextHex(isPrivate)}\">"
                + $"<head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>{title}</title><link rel=\"stylesheet\" href=\"/ui.css\"></head><body data-page=\"{page}\"><script type=\"module\" src=\"/{script}.js\"></script></body></html>";
        }
    }
}
