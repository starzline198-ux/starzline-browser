using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Shapes;
using System.Windows.Threading;
using Microsoft.Web.WebView2.Core;
using Starzline.Core;
using Starzline.Engine;

namespace Starzline.UI
{
    sealed partial class MainWindow
    {
        // ---------- floating panels: made when opened, gone when closed ----------
        readonly List<FloatingPanel> floating = new List<FloatingPanel>();
        FloatingPanel Panel(double width) { CloseFloating(); var p = new FloatingPanel(this, width); floating.Add(p); p.Closed += (s, e) => floating.Remove(p); return p; }
        void CloseFloating() { foreach (var p in floating.ToList()) p.IsOpen = false; }

        static TextBlock Head(string s) => new TextBlock { Text = s, FontSize = 14, FontWeight = FontWeights.SemiBold, Margin = new Thickness(8, 6, 8, 8) };
        static TextBlock Soft(string s, double size = 12.5) => new TextBlock { Text = s, FontSize = size, TextWrapping = TextWrapping.Wrap }.Res(TextBlock.ForegroundProperty, "Text2");
        static Button Btn(string text, Action run, bool primary = false) { var b = new Button { Content = text }.Res(StyleProperty, primary ? "PrimaryButton" : "TextButton"); b.Click += (s, e) => run(); return b; }

        DispatcherTimer toastTimer; Popup toast;
        public void Toast(string text)
        {
            if (toast != null) toast.IsOpen = false; toastTimer?.Stop();
            var card = new Border { CornerRadius = new CornerRadius(11), Padding = new Thickness(15, 10, 15, 10), Child = new TextBlock { Text = text, FontSize = 13, MaxWidth = 420, TextWrapping = TextWrapping.Wrap }.Res(TextBlock.ForegroundProperty, "Text"), BorderThickness = new Thickness(1) }.Res(Border.BackgroundProperty, "Raised").Res(Border.BorderBrushProperty, "Line"); card.SetResourceReference(TextBlock.FontFamilyProperty, "UiFont");
            var p = toast = new Popup { AllowsTransparency = true, PlacementTarget = content, Placement = PlacementMode.Custom, Child = card, Focusable = false, CustomPopupPlacementCallback = (pop, t, o) => new[] { new CustomPopupPlacement(new Point((t.Width - pop.Width) / 2, t.Height - pop.Height - 24), PopupPrimaryAxis.None) } }; p.Resources.MergedDictionaries.Add(ThemeResources); AutomationProperties.SetName(card, text); p.IsOpen = true;
            toastTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(3.2) }; toastTimer.Tick += (s, e) => { p.IsOpen = false; toastTimer.Stop(); }; toastTimer.Start();
        }

        // ---------- main menu ----------
        void ShowMainMenu()
        {
            string K(string id) => Commands.KeysFor(id); MenuItem C(string text, string icon, string id) => Menus.Item(text, icon, () => Run(id), K(id));
            var zoom = ActiveTab?.Controller?.ZoomFactor ?? 1; var zoomText = new TextBlock { Text = Math.Round(zoom * 100) + "%", Width = 44, TextAlignment = TextAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
            void Z(double by) { var c = ActiveTab?.Controller; if (c == null) return; c.ZoomFactor = by == 0 ? 1 : Math.Max(.25, Math.Min(5, Math.Round(c.ZoomFactor * 10 + by) / 10)); zoomText.Text = Math.Round(c.ZoomFactor * 100) + "%"; }
            Button ZB(string icon, string name, Action a) { var b = new Button { Content = Ui.Icon(icon, 14), Width = 30, Height = 26 }.Res(StyleProperty, "IconButton"); AutomationProperties.SetName(b, name); b.Click += (s, e) => { a(); e.Handled = true; }; return b; }
            var zoomRow = new MenuItem { StaysOpenOnClick = true, Icon = Ui.Icon("zoom-in", 15, "Text2"), Header = new StackPanel { Orientation = Orientation.Horizontal, Children = { new TextBlock { Text = "Zoom", Width = 92, VerticalAlignment = VerticalAlignment.Center }, ZB("minus", "Zoom out", () => Z(-1)), zoomText, ZB("plus", "Zoom in", () => Z(1)), ZB("maximize", "Full screen", () => { menu.IsOpen = false; Run("fullscreen"); }) } } };
            var recent = Menus.Item("Recently closed", "history", null); foreach (var (tab, at) in closed.Take(10)) { var one = tab; recent.Items.Add(Menus.Item(string.IsNullOrEmpty(tab.title) ? Omnibox.Display(tab.url) : tab.title, null, () => { OpenTab(null, true, null, one); })); } recent.IsEnabled = closed.Count > 0;
            menu = Menus.Make(this, C("New tab", "plus", "newTab"), C("New window", "app-window", "newWindow"), C("New private window", "eye-off", "newPrivate"), "-", C("History", "clock", "history"), recent, C("Bookmarks", "bookmark", "bookmarks"), C("Downloads", "download", "downloads"), Menus.Item("Extensions", "puzzle", () => OpenInternal("extensions")), "-",
                C("Memory manager", "gauge", "memory"), C("Suspend background tabs", "moon", "suspendOthers"), "-", zoomRow, Menus.Item("Find on page", "search", FindOnPage, "Ctrl+F"), Menus.Item("Print", "printer", () => ActiveTab?.Core?.ShowPrintUI(), "Ctrl+P"), "-", Menus.Item("Settings", "settings", () => OpenInternal("settings")), Menus.Item("Exit", "x", App.Quit));
            Menus.Under(menu, menuButton);
        }
        ContextMenu menu;
        void FindOnPage() { var c = ActiveTab?.Core; if (c == null) return; FocusPage(); try { var o = c.Environment.CreateFindOptions(); o.FindTerm = ""; c.Find.StartAsync(o); } catch (Exception ex) { Log.Error("Find", ex); } }

        public ContextMenu TabMenu(BrowserTab t)
        {
            var i = Tabs.IndexOf(t); var web = Omnibox.IsWebUrl(t.Url); var h = Omnibox.HostOf(t.Url); var kept = Settings.Current.neverSuspend.Contains(h);
            void CloseMany(IEnumerable<BrowserTab> l) { foreach (var x in l.Where(x => !x.Pinned).ToList()) CloseTab(x); }
            return Menus.Make(this, Menus.Item("New tab", "plus", () => { OpenTab("starzline://newtab/", true, null, null, i + 1); address.FocusAll(); }), Menus.Item("Reload", "rotate-cw", () => t.Reload()), Menus.Item("Duplicate", "copy", () => { var s = t.Save(); s.pinned = false; OpenTab(null, true, null, s, i + 1); }),
                Menus.Item(t.Pinned ? "Unpin" : "Pin", t.Pinned ? "pin-off" : "pin", () => TogglePin(t)), Menus.Item(t.Muted ? "Unmute" : "Mute", t.Muted ? "volume-2" : "volume-x", () => ToggleMute(t)), "-",
                Menus.Item("Suspend tab", "moon", () => SuspendTab(t), null, t.Core != null), web && !Private ? Menus.Item(kept ? "Let this site be suspended" : "Never suspend this site", kept ? "moon" : "sun", () => { if (kept) Settings.Current.neverSuspend.Remove(h); else Settings.Current.neverSuspend.Add(h); Settings.Touch("neverSuspend"); Toast(kept ? h + " can be suspended again." : h + " will stay awake in the background."); }) : null, "-",
                Menus.Item("Close", "x", () => CloseTab(t), Commands.KeysFor("closeTab")), Menus.Item("Close other tabs", null, () => CloseMany(Tabs.Where(x => x != t)), null, Tabs.Count > 1), Menus.Item("Close tabs to the right", null, () => CloseMany(Tabs.Skip(i + 1)), null, i < Tabs.Count - 1), Menus.Item("Reopen closed tab", null, () => Run("reopenTab"), Commands.KeysFor("reopenTab"), closed.Count > 0));
        }

        // ---------- tab search ----------
        void ShowTabSearch()
        {
            var p = Panel(360); var box = new TextBox { Margin = new Thickness(2, 2, 2, 8) }.Res(StyleProperty, "Input"); AutomationProperties.SetName(box, "Search open tabs"); var list = new StackPanel(); BrowserTab first = null;
            void Fill()
            {
                list.Children.Clear(); first = null;
                foreach (var t in Tabs.Where(t => (t.DisplayTitle + " " + t.Url).IndexOf(box.Text.Trim(), StringComparison.OrdinalIgnoreCase) >= 0).OrderByDescending(t => t.LastActive))
                {
                    var tab = t; if (first == null) first = t; var g = new DockPanel(); var x = new Button { Content = Ui.Icon("x", 13), Width = 24, Height = 24 }.Res(StyleProperty, "IconButton"); x.Click += (s, e) => { e.Handled = true; CloseTab(tab); if (Tabs.Count > 0) Fill(); }; AutomationProperties.SetName(x, "Close tab"); DockPanel.SetDock(x, Dock.Right); g.Children.Add(x);
                    FrameworkElement ic = t.Icon != null ? (FrameworkElement)new Image { Source = t.Icon, Width = 16, Height = 16 } : Ui.Icon("globe", 15, "Text2"); DockPanel.SetDock(ic, Dock.Left); g.Children.Add(ic);
                    g.Children.Add(new StackPanel { Margin = new Thickness(11, 0, 6, 0), Children = { new TextBlock { Text = t.DisplayTitle, TextTrimming = TextTrimming.CharacterEllipsis }, new TextBlock { Text = t.State == TabState.Suspended ? "Suspended" : t.IsInternal ? "Starzline" : Omnibox.HostOf(t.Url), FontSize = 11.5 }.Res(TextBlock.ForegroundProperty, "Text2") } });
                    var row = new Button { Content = g }.Res(StyleProperty, "Row"); AutomationProperties.SetName(row, t.DisplayTitle); row.Click += (s, e) => { p.IsOpen = false; Activate(tab); FocusPage(); }; list.Children.Add(row);
                }
                if (first == null) list.Children.Add(new Border { Padding = new Thickness(10, 6, 10, 10), Child = Soft("No open tabs match that.") });
            }
            box.TextChanged += (s, e) => Fill(); box.KeyDown += (s, e) => { if (e.Key == Key.Enter && first != null) { p.IsOpen = false; Activate(first); FocusPage(); } };
            Fill(); p.Card.Child = new StackPanel { Children = { box, new ScrollViewer { MaxHeight = 420, VerticalScrollBarVisibility = ScrollBarVisibility.Auto, Content = list } } }; p.OpenRightOf(tabSearch); Dispatcher.BeginInvoke((Action)(() => { box.Focus(); Keyboard.Focus(box); }), DispatcherPriority.Input);
        }

        // ---------- site information ----------
        public async void ShowSiteInfo(FrameworkElement anchor)
        {
            var t = ActiveTab; if (t?.Core == null || !Omnibox.IsWebUrl(t.Url)) return; var h = Omnibox.HostOf(t.Url); var bad = t.CertErrorHost == h; var secure = t.Url.StartsWith("https:") && !bad; var p = Panel(330); var s = new StackPanel(); p.Card.Child = s; s.Children.Add(Head(h));
            var line = new DockPanel { Margin = new Thickness(8, 0, 8, 10) }; var ic = Ui.Icon(secure ? "lock" : "triangle-alert", 16, secure ? "AccentText" : "Danger"); ic.VerticalAlignment = VerticalAlignment.Top; line.Children.Add(ic);
            line.Children.Add(new StackPanel { Margin = new Thickness(10, 0, 0, 0), Children = { new TextBlock { Text = secure ? "Connection is secure" : bad ? "Certificate problem" : "Connection is not secure" }, Soft(secure ? "What you send to this site is encrypted on the way." : bad ? "This site couldn't prove who it is. Don't enter passwords or card numbers." : "Others on the network could read what you send. Don't enter passwords or card numbers.", 12) } }); s.Children.Add(line);
            if (!Private)
            {
                var off = Settings.Current.shieldOff.Contains(h); s.Children.Add(Row("shield", "Shield: " + (!Settings.Current.shield ? "off everywhere" : off ? "off for this site" : "blocking ads and trackers"), Settings.Current.shield ? off ? "Turn on" : "Turn off" : null, async () => { p.IsOpen = false; if (off) Settings.Current.shieldOff.Remove(h); else Settings.Current.shieldOff.Add(h); Settings.Touch("shieldOff"); await Task.Delay(900); t.Reload(); }));
            }
            p.OpenBelow(anchor);
            try
            {
                foreach (var x in (await t.Core.Profile.GetNonDefaultPermissionSettingsAsync()).Where(x => Omnibox.HostOf(x.PermissionOrigin) == h)) { var one = x; s.Children.Add(Row("sliders-horizontal", PermissionName(x.PermissionKind) + ": " + (x.PermissionState == CoreWebView2PermissionState.Allow ? "allowed" : "blocked"), "Reset", async () => { p.IsOpen = false; await t.Core.Profile.SetPermissionStateAsync(one.PermissionKind, one.PermissionOrigin, CoreWebView2PermissionState.Default); t.Reload(); })); }
                var cookies = await t.Core.CookieManager.GetCookiesAsync(t.Url); s.Children.Add(Row("cookie", cookies.Count == 1 ? "1 cookie" : cookies.Count + " cookies", cookies.Count > 0 ? "Clear" : null, () => { p.IsOpen = false; foreach (var c in cookies) t.Core.CookieManager.DeleteCookie(c); t.Reload(); Toast("Cleared cookies for " + h + ". You may need to sign in again."); }));
            }
            catch (Exception ex) { Log.Error("Site info", ex); }
        }
        public static string PermissionName(CoreWebView2PermissionKind k) { var n = System.Text.RegularExpressions.Regex.Replace(k.ToString(), "(?<=[a-z])([A-Z])", m => " " + m.Value.ToLowerInvariant()); return n == "Geolocation" ? "Location" : n; }
        FrameworkElement Row(string icon, string text, string action, Action run)
        {
            var g = new DockPanel { Margin = new Thickness(8, 4, 4, 4), MinHeight = 30 }; if (action != null) { var b = Btn(action, run); b.Height = 26; DockPanel.SetDock(b, Dock.Right); g.Children.Add(b); } g.Children.Add(Ui.Icon(icon, 16, "Text2")); g.Children.Add(new TextBlock { Text = text, Margin = new Thickness(10, 0, 8, 0), VerticalAlignment = VerticalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis }); return g;
        }

        // ---------- bookmark editor ----------
        void ShowBookmarkEditor()
        {
            var t = ActiveTab; if (!Omnibox.IsWebUrl(t.Url)) { Toast("Only web pages can be bookmarked."); return; } var b = Bookmarks.ByUrl(t.Url); var fresh = b == null; if (fresh) b = Bookmarks.Add(t.DisplayTitle, t.Url); var p = Panel(320);
            var name = new TextBox { Text = b.title, Margin = new Thickness(0, 5, 0, 12) }.Res(StyleProperty, "Input"); AutomationProperties.SetName(name, "Bookmark name"); var folders = Bookmarks.Folders.ToList(); var parent = Bookmarks.ParentOf(b.id); var where = Btn(parent.title, null); where.HorizontalContentAlignment = HorizontalAlignment.Left; where.Margin = new Thickness(0, 5, 0, 16);
            where = Btn(parent.title, () => { var m = Menus.Make(this); foreach (var f in folders) { var x = f; m.Items.Add(Menus.Item(f.title, "folder", () => { Bookmarks.Move(b.id, x.id, -1); where.Content = x.title; })); } m.PlacementTarget = where; m.Placement = PlacementMode.Bottom; p.StaysOpen = true; m.Closed += (s, e) => p.StaysOpen = false; m.IsOpen = true; }); where.Margin = new Thickness(0, 5, 0, 16);
            void Save() { if (Bookmarks.Find(b.id) != null && name.Text.Trim() != "" && name.Text != b.title) Bookmarks.Edit(b.id, name.Text.Trim(), null); }
            var row = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Children = { Btn("Remove", () => { Bookmarks.Remove(b.id); p.IsOpen = false; }) } }; var done = Btn("Done", () => p.IsOpen = false, true); done.Margin = new Thickness(8, 0, 0, 0); row.Children.Add(done);
            var head = Head(fresh ? "Bookmark added" : "Edit bookmark"); head.Margin = new Thickness(0, 4, 0, 12); p.Card.Padding = new Thickness(16, 12, 16, 16); p.Card.Child = new StackPanel { Children = { head, Soft("Name"), name, Soft("Folder"), where, row } }; p.Closed += (s, e) => Save(); name.KeyDown += (s, e) => { if (e.Key == Key.Enter) p.IsOpen = false; };
            p.PlacementTarget = address; p.OpenRightOf(address); Dispatcher.BeginInvoke((Action)(() => { name.Focus(); Keyboard.Focus(name); name.SelectAll(); }), DispatcherPriority.Input);
        }

        // ---------- downloads ----------
        FloatingPanel downloadsPanel; StackPanel downloadsList; DateTime lastDraw;
        void ShowDownloads()
        {
            if (WindowState == WindowState.Minimized || full) return; downloadsPanel = Panel(370); downloadsList = new StackPanel(); var all = Btn("See all downloads", () => { CloseFloating(); OpenInternal("downloads"); }); all.Margin = new Thickness(6, 8, 6, 4); all.HorizontalAlignment = HorizontalAlignment.Left;
            downloadsPanel.Card.Child = new StackPanel { Children = { Head("Downloads"), downloadsList, all } }; downloadsPanel.Closed += (s, e) => { downloadsPanel = null; downloadsList = null; }; DrawDownloads(); downloadsPanel.OpenRightOf(downloadsButton);
        }
        void OnDownloads()
        {
            var active = Downloads.Active.Any(); downloadsButton.Visibility = active || Downloads.All.Any() ? Visibility.Visible : Visibility.Collapsed; ((Path)downloadsButton.Content).SetResourceReference(Shape.StrokeProperty, active ? "AccentText" : "Text"); DrawDownloads();
        }
        public static string DownloadStatus(DownloadItem d)
        {
            if (d.state == "done") return Shell.Size(d.total); if (d.state == "cancelled") return "Cancelled"; if (d.state == "failed") return d.error ?? "Didn't finish";
            var size = Shell.Size(d.received) + (d.total > 0 ? " of " + Shell.Size(d.total) : ""); if (d.state == "paused") return size + ", paused"; if (d.speed <= 0) return size;
            var left = d.total > 0 ? TimeSpan.FromSeconds((d.total - d.received) / d.speed) : TimeSpan.Zero; return size + " at " + Shell.Size(d.speed) + "/s" + (left.TotalSeconds < 1 ? "" : left.TotalMinutes >= 60 ? ", " + (int)left.TotalHours + " h left" : left.TotalSeconds > 60 ? ", " + (int)left.TotalMinutes + " min left" : ", " + (int)left.TotalSeconds + " s left");
        }
        void DrawDownloads()
        {
            if (downloadsList == null) return; downloadsList.Children.Clear(); var some = Downloads.All.Take(5).ToList(); if (some.Count == 0) downloadsList.Children.Add(new Border { Padding = new Thickness(8, 0, 8, 8), Child = Soft("Files you download will show up here.") });
            foreach (var d in some)
            {
                var g = new DockPanel { Margin = new Thickness(8, 6, 2, 6) }; var acts = new StackPanel { Orientation = Orientation.Horizontal }; DockPanel.SetDock(acts, Dock.Right); g.Children.Add(acts);
                void A(string icon, string name, string act) { var b = Tool(icon, name, () => Downloads.Do(d.id, act)); b.Width = 28; b.Height = 28; b.Content = Ui.Icon(icon, 14); acts.Children.Add(b); }
                if (d.state == "active") A("pause", "Pause", "pause"); if (d.state == "paused" || d.state == "failed" && d.canResume) A("play", "Resume", "resume"); if (d.Running) A("x", "Cancel", "cancel"); if (d.state == "done") A("folder", "Show in folder", "folder");
                g.Children.Add(Ui.Icon(d.state == "failed" ? "circle-alert" : "file", 17, d.state == "failed" ? "Danger" : "Text2")); var info = new StackPanel { Margin = new Thickness(11, 0, 6, 0), Children = { new TextBlock { Text = d.Name, TextTrimming = TextTrimming.CharacterEllipsis }, Soft(DownloadStatus(d), 12) } };
                if (d.Running && d.total > 0) { var bar = new Grid { Height = 3, Margin = new Thickness(0, 5, 0, 0) }; var done = Math.Max(0, Math.Min(1, (double)d.received / d.total)); bar.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(done, GridUnitType.Star) }); bar.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1 - done, GridUnitType.Star) }); var trk = new Rectangle { RadiusX = 1.5, RadiusY = 1.5 }.Res(Shape.FillProperty, "Line"); Grid.SetColumnSpan(trk, 2); bar.Children.Add(trk); bar.Children.Add(new Rectangle { RadiusX = 1.5, RadiusY = 1.5 }.Res(Shape.FillProperty, "Accent")); info.Children.Add(bar); }
                if (d.state == "done") { info.Cursor = Cursors.Hand; info.Background = Brushes.Transparent; info.MouseLeftButtonUp += (s, e) => Downloads.Do(d.id, "open"); info.ToolTip = "Open file"; } g.Children.Add(info); downloadsList.Children.Add(g);
            }
        }
    }

    /// <summary>The row of bookmarks under the toolbar. What doesn't fit goes in a menu at the end.</summary>
    sealed class BookmarkBar : DockPanel
    {
        readonly MainWindow window; readonly StackPanel row = new StackPanel { Orientation = Orientation.Horizontal, ClipToBounds = true }; readonly Button more;
        public BookmarkBar(MainWindow w)
        {
            window = w; Height = 34; Margin = new Thickness(8, 0, 8, 2); Visibility = Visibility.Collapsed; more = new Button { Content = Ui.Icon("chevron-right", 14), Width = 28, Height = 26 }.Res(StyleProperty, "IconButton"); AutomationProperties.SetName(more, "More bookmarks"); SetDock(more, Dock.Right); more.Click += (s, e) => { var m = Menus.Make(window); foreach (var b in Bookmarks.Root.bar.children.Skip(row.Children.OfType<UIElement>().Count(x => x.Visibility == Visibility.Visible))) m.Items.Add(Entry(b)); Menus.Under(m, more); };
            Children.Add(more); Children.Add(row); SizeChanged += (s, e) => Fit(); Loaded += (s, e) => Draw(); IsVisibleChanged += (s, e) => { if (IsVisible) Draw(); };
        }
        MenuItem Entry(Bookmark b)
        {
            if (b.IsFolder) { var f = Menus.Item(b.title, "folder", null); if (b.children.Count == 0) f.Items.Add(Menus.Item("Empty", null, null, null, false)); foreach (var c in b.children) f.Items.Add(Entry(c)); return f; }
            var m = Menus.Item(string.IsNullOrEmpty(b.title) ? Omnibox.Display(b.url) : b.title, "globe", () => Open(b, false)); var fav = Favicons.Get(b.url); if (fav != null) m.Icon = new Image { Source = fav, Width = 15, Height = 15 }; return m;
        }
        void Open(Bookmark b, bool newTab) { if (newTab) window.OpenTab(b.url, false); else { window.ActiveTab.Navigate(b.url); window.FocusPage(); } }
        public void Draw()
        {
            if (!IsVisible) return; row.Children.Clear();
            foreach (var b in Bookmarks.Root.bar.children.Take(60))
            {
                var fav = b.IsFolder ? null : Favicons.Get(b.url); var ic = fav != null ? (FrameworkElement)new Image { Source = fav, Width = 15, Height = 15 } : Ui.Icon(b.IsFolder ? "folder" : "globe", 14, "Text2"); var text = new TextBlock { Text = string.IsNullOrEmpty(b.title) && !b.IsFolder ? Omnibox.HostOf(b.url) : b.title, FontSize = 12.5, MaxWidth = 150, TextTrimming = TextTrimming.CharacterEllipsis, Margin = new Thickness(7, 0, 0, 0), VerticalAlignment = VerticalAlignment.Center };
                var x = new Button { Content = new StackPanel { Orientation = Orientation.Horizontal, Children = { ic, text } }, Padding = new Thickness(8, 0, 9, 0), Height = 27, Margin = new Thickness(0, 0, 2, 0) }.Res(StyleProperty, "Row"); AutomationProperties.SetName(x, b.title);
                x.Click += (s, e) => { if (b.IsFolder) { var m = Menus.Make(window); if (b.children.Count == 0) m.Items.Add(Menus.Item("Empty", null, null, null, false)); foreach (var c in b.children) m.Items.Add(Entry(c)); m.PlacementTarget = x; m.Placement = PlacementMode.Bottom; m.IsOpen = true; } else Open(b, Keyboard.Modifiers == ModifierKeys.Control); };
                x.PreviewMouseDown += (s, e) => { if (e.ChangedButton == MouseButton.Middle && !b.IsFolder) Open(b, true); };
                x.MouseRightButtonUp += (s, e) => { var m = Menus.Make(window, b.IsFolder ? null : Menus.Item("Open in new tab", "plus", () => Open(b, true)), b.IsFolder || window.Private ? null : Menus.Item("Open in private window", "eye-off", () => App.OpenWindow(true, b.url)), Menus.Item("Edit bookmarks", "pencil", () => window.OpenInternal("bookmarks")), "-", Menus.Item("Delete", "trash-2", () => Bookmarks.Remove(b.id))); m.IsOpen = true; e.Handled = true; }; row.Children.Add(x);
            }
            Fit();
        }
        void Fit()
        {
            var room = ActualWidth - 32; double used = 0; var hidden = Bookmarks.Root.bar.children.Count > 60; foreach (UIElement x in row.Children) { x.Visibility = Visibility.Visible; x.Measure(new Size(double.PositiveInfinity, 30)); used += x.DesiredSize.Width; if (used > room) { x.Visibility = Visibility.Collapsed; hidden = true; } } more.Visibility = hidden ? Visibility.Visible : Visibility.Collapsed;
        }
    }
}
