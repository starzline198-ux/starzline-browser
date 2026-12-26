using System;
using System.Collections.Generic;
using System.Linq;
using Microsoft.Web.WebView2.Core;
using Starzline.Core;

namespace Starzline.Engine
{
    /// <summary>Adjusts the right-click menu on web pages: tabs instead of windows, your search engine, and the assistant.</summary>
    static class PageMenu
    {
        public static void Customise(BrowserTab tab, CoreWebView2ContextMenuRequestedEventArgs e)
        {
            var env = BrowserEngine.Env; if (env == null) return;
            var items = e.MenuItems; var t = e.ContextMenuTarget; var add = new List<CoreWebView2ContextMenuItem>();
            CoreWebView2ContextMenuItem Item(string label, Action run)
            {
                var i = env.CreateContextMenuItem(label.Replace("&", "&&"), null, CoreWebView2ContextMenuItemKind.Command);
                i.CustomItemSelected += (s, a) => System.Windows.Application.Current.Dispatcher.BeginInvoke(run); return i;
            }
            var drop = new HashSet<string> { "openLinkInNewWindow", "share", "webCapture", "webSelect" };
            for (var n = items.Count - 1; n >= 0; n--) if (drop.Contains(items[n].Name)) items.RemoveAt(n);

            if (t.HasLinkUri && Omnibox.IsWebUrl(t.LinkUri))
            {
                var link = t.LinkUri;
                add.Add(Item("Open link in new tab", () => tab.Window.OpenTab(link, false, tab)));
                if (!tab.Private) add.Add(Item("Open link in private window", () => App.OpenWindow(true, link)));
            }
            if (t.HasSelection && !string.IsNullOrWhiteSpace(t.SelectionText))
            {
                var text = t.SelectionText.Trim(); var shown = text.Length > 28 ? text.Substring(0, 28).TrimEnd() + "…" : text; shown = shown.Replace("\n", " ").Replace("\r", "");
                add.Add(Item($"Search {SearchEngines.Name} for “{shown}”", () => tab.Window.OpenTab(SearchEngines.UrlFor(text), true, tab)));
                if (!tab.Private && Settings.Current.aiButton) add.Add(Item("Ask Orb about this", () => tab.Window.AskAssistant(text)));
            }
            if (add.Count > 0)
            {
                add.Add(env.CreateContextMenuItem("", null, CoreWebView2ContextMenuItemKind.Separator));
                for (var n = 0; n < add.Count; n++) items.Insert(n, add[n]);
            }
        }
    }
}
