using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Effects;
using System.Windows.Shapes;
using Starzline.Core;
using Starzline.Engine;

namespace Starzline.UI
{
    /// <summary>The address and search box, with its suggestion list.</summary>
    sealed class AddressBar : Grid
    {
        readonly MainWindow window; readonly Border field, ring; readonly TextBox box; readonly TextBlock shown; readonly Run host, rest; readonly TextBlock hint;
        readonly Button site, star; readonly Path siteIcon, starIcon; readonly TextBlock siteText;
        readonly Popup popup; readonly StackPanel list; readonly Border card; List<Suggestion> items = new List<Suggestion>(); int selected = -1;
        string typed = ""; bool programmatic, noComplete; CancellationTokenSource online; BrowserTab editing;

        public AddressBar(MainWindow w)
        {
            window = w; VerticalAlignment = VerticalAlignment.Center;
            field = new Border { CornerRadius = new CornerRadius(10) }.Res(Border.BackgroundProperty, "Field");
            ring = new Border { CornerRadius = new CornerRadius(11), BorderThickness = new Thickness(2), Margin = new Thickness(-1), Opacity = 0, IsHitTestVisible = false }.Res(Border.BorderBrushProperty, "Accent");
            siteIcon = Ui.Icon("search", 14, "Text2"); siteText = new TextBlock { FontSize = 12, Margin = new Thickness(6, 0, 2, 0), VerticalAlignment = VerticalAlignment.Center, Visibility = Visibility.Collapsed };
            site = new Button { Content = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(6, 0, 6, 0), Children = { siteIcon, siteText } }, Width = double.NaN, MinWidth = 28, Height = 26, Margin = new Thickness(4, 0, 2, 0) }.Res(StyleProperty, "IconButton");
            site.Click += (s, e) => window.ShowSiteInfo(site); AutomationProperties.SetName(site, "Site information");
            box = new TextBox { VerticalContentAlignment = VerticalAlignment.Center, Opacity = 0 }.Res(StyleProperty, "BareInput"); AutomationProperties.SetName(box, "Address and search bar"); AutomationProperties.SetAutomationId(box, "Address");
            host = new Run(); rest = new Run(); rest.SetResourceReference(TextElementForeground, "Text2");
            shown = new TextBlock { FontSize = 13.5, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(2, 0, 0, 0), TextTrimming = TextTrimming.CharacterEllipsis, IsHitTestVisible = false, Inlines = { host, rest } }.Res(TextBlock.ForegroundProperty, "Text");
            hint = new TextBlock { FontSize = 13.5, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(2, 0, 0, 0), IsHitTestVisible = false }.Res(TextBlock.ForegroundProperty, "Text2");
            starIcon = Ui.Icon("star", 15); star = new Button { Content = starIcon, Width = 30, Height = 26, Margin = new Thickness(0, 0, 4, 0), ToolTip = "Bookmark this page (Ctrl+D)" }.Res(StyleProperty, "IconButton"); star.Click += (s, e) => window.Run("bookmark"); AutomationProperties.SetName(star, "Bookmark this page");
            var g = new Grid { ColumnDefinitions = { new ColumnDefinition { Width = GridLength.Auto }, new ColumnDefinition(), new ColumnDefinition { Width = GridLength.Auto } } };
            var mid = new Grid { Cursor = Cursors.IBeam, Background = Brushes.Transparent, Children = { hint, shown, box } }; SetColumn(mid, 1); SetColumn(star, 2);
            g.Children.Add(site); g.Children.Add(mid); g.Children.Add(star); field.Child = g; Children.Add(field); Children.Add(ring);

            list = new StackPanel(); card = new Border { Child = list, Margin = new Thickness(12, 5, 12, 16), Padding = new Thickness(5), CornerRadius = new CornerRadius(14), BorderThickness = new Thickness(1), Effect = new DropShadowEffect { BlurRadius = 18, ShadowDepth = 3, Direction = 270, Opacity = .3 } }.Res(Border.BackgroundProperty, "Raised").Res(Border.BorderBrushProperty, "Line");
            popup = new Popup { Child = card, AllowsTransparency = true, StaysOpen = true, Placement = PlacementMode.Bottom, PlacementTarget = this, HorizontalOffset = -12, Focusable = false }; popup.Resources.MergedDictionaries.Add(w.ThemeResources); card.SetResourceReference(TextBlock.FontFamilyProperty, "UiFont");

            mid.MouseLeftButtonDown += (s, e) => { if (!box.IsKeyboardFocused) { FocusAll(); e.Handled = true; } };
            box.PreviewMouseLeftButtonDown += (s, e) => { if (!box.IsKeyboardFocusWithin) { FocusAll(); e.Handled = true; } };
            box.GotKeyboardFocus += (s, e) => Editing(true); box.LostKeyboardFocus += (s, e) => { if (!(e.NewFocus is ContextMenu) && !(e.NewFocus is MenuItem)) Editing(false); };
            box.TextChanged += (s, e) => OnText(); box.PreviewKeyDown += OnKey; w.Deactivated += (s, e) => Close(); w.LocationChanged += (s, e) => Close();
            box.ContextMenuOpening += (s, e) => { e.Handled = true; EditMenu(); };
            SetHeight();
        }
        static readonly DependencyProperty TextElementForeground = System.Windows.Documents.TextElement.ForegroundProperty;
        sealed class Run : System.Windows.Documents.Run { }

        public void SetHeight() => Height = Settings.Current.density == "compact" ? 30 : 34;
        public bool HasFocus => box.IsKeyboardFocused;
        public void FocusAll() { box.Focus(); Keyboard.Focus(box); box.SelectAll(); }

        void EditMenu()
        {
            var clip = ""; try { clip = Clipboard.GetText().Trim(); } catch { }
            var m = Menus.Make(window, Menus.Item("Cut", null, box.Cut, "Ctrl+X", box.SelectionLength > 0), Menus.Item("Copy", "copy", box.Copy, "Ctrl+C", box.SelectionLength > 0), Menus.Item("Paste", "clipboard", box.Paste, "Ctrl+V", clip != ""),
                Menus.Item(clip != "" && !Omnibox.Resolve(clip).IsSearch ? "Paste and go" : "Paste and search", null, () => Go(Omnibox.Resolve(clip.Replace("\r", "").Replace("\n", " ")), false), null, clip != ""), "-", Menus.Item("Select all", null, box.SelectAll, "Ctrl+A"));
            m.PlacementTarget = box; m.IsOpen = true;
        }

        void Editing(bool on)
        {
            if (on) { editing = window.ActiveTab; SetText(FullUrl()); typed = box.Text; box.SelectAll(); }
            else { Close(); online?.Cancel(); }
            box.Opacity = on ? 1 : 0; shown.Visibility = on ? Visibility.Collapsed : Visibility.Visible; ring.Animate(OpacityProperty, on ? 1 : 0, 130); Refresh();
        }

        string FullUrl() { var u = window.ActiveTab?.Url ?? ""; return Omnibox.Display(u) == "" ? "" : u; }
        void SetText(string s) { programmatic = true; box.Text = s; programmatic = false; }

        /// <summary>Shows the current page. Never overwrites what someone is typing.</summary>
        public void Refresh()
        {
            var t = window.ActiveTab; if (t == null) return; var on = box.IsKeyboardFocused;
            if (on && editing != t) { editing = t; SetText(FullUrl()); typed = box.Text; box.SelectAll(); Close(); }
            var d = Omnibox.Display(t.Url); var web = Omnibox.IsWebUrl(t.Url); var cut = web ? d.IndexOf('/') : -1; if (cut < 0) cut = d.Length;
            host.Text = d.Substring(0, cut); rest.Text = d.Substring(cut);
            hint.Text = d == "" || on ? "Search " + SearchEngines.Name + " or type an address" : ""; hint.Visibility = (on ? box.Text == "" : d == "") ? Visibility.Visible : Visibility.Collapsed;
            var warn = web && (t.Url.StartsWith("http:") || t.CertErrorHost != null && t.CertErrorHost == Omnibox.HostOf(t.Url)) && !IsLocal(t.Url);
            siteIcon.SetIcon(d == "" ? "search" : t.IsInternal ? "star" : warn ? "triangle-alert" : web && t.Url.StartsWith("https:") ? "lock" : "info");
            siteIcon.SetResourceReference(Shape.StrokeProperty, warn ? "Danger" : t.IsInternal && d != "" ? "AccentText" : "Text2"); siteText.Text = warn ? "Not secure" : ""; siteText.SetResourceReference(TextBlock.ForegroundProperty, "Danger"); siteText.Visibility = warn ? Visibility.Visible : Visibility.Collapsed;
            site.IsEnabled = web; AutomationProperties.SetHelpText(site, warn ? "Not secure" : web ? "Secure connection" : "");
            var marked = Bookmarks.ByUrl(t.Url) != null; star.Visibility = web ? Visibility.Visible : Visibility.Collapsed; if (marked) starIcon.SetResourceReference(Shape.FillProperty, "Accent"); else starIcon.Fill = null; starIcon.SetResourceReference(Shape.StrokeProperty, marked ? "Accent" : "Text2");
        }
        static bool IsLocal(string url) { var h = new Uri(url); return h.IsLoopback; }

        // ---------- suggestions ----------

        void OnText()
        {
            hint.Visibility = box.Text == "" ? Visibility.Visible : Visibility.Collapsed; if (programmatic) return;
            var grew = box.Text.Length > typed.Length && box.CaretIndex == box.Text.Length; typed = box.Text; online?.Cancel();
            if (typed.Trim() == "") { Close(); return; }
            items = window.ActiveTab.Private ? Suggest.Local(typed, new (int, string, string)[0]).Where(x => x.Kind != "history").ToList() : Suggest.Local(typed, window.Tabs.Where(t => t != window.ActiveTab && Omnibox.IsWebUrl(t.Url)).Select(t => (t.Id, t.DisplayTitle, t.Url)));
            if (grew && !noComplete) Complete(); selected = 0; Draw();
            if (!window.ActiveTab.Private && Suggest.MaySend(typed)) FetchOnline(typed);
        }

        // finishes "yout" to "youtube.com" when it's somewhere you've been
        void Complete()
        {
            var t = typed.Trim(); if (t.Contains(" ") || t.Contains("/")) return;
            var hit = items.FirstOrDefault(i => (i.Kind == "history" || i.Kind == "bookmark") && Omnibox.HostOf(i.Url).StartsWith(t, StringComparison.OrdinalIgnoreCase)); if (hit == null) return;
            var h = Omnibox.HostOf(hit.Url); var root = new Uri(hit.Url).GetLeftPart(UriPartial.Authority) + "/";
            items.Insert(0, new Suggestion { Kind = "go", Text = h, Detail = "Go to address", Url = root });
            programmatic = true; box.Text = typed + h.Substring(t.Length); box.Select(typed.Length, h.Length - t.Length); programmatic = false;
        }

        async void FetchOnline(string q)
        {
            var c = online = new CancellationTokenSource();
            try
            {
                await Task.Delay(90, c.Token); var more = await Suggest.OnlineAsync(q, c.Token); if (c.IsCancellationRequested || typed != q || !box.IsKeyboardFocused) return;
                var known = new HashSet<string>(items.Where(i => i.Kind == "search").Select(i => i.Text), StringComparer.OrdinalIgnoreCase);
                var extra = more.Where(known.Add).Select(m => new Suggestion { Kind = "search", Text = m, Detail = "", Url = SearchEngines.UrlFor(m) }).ToList();
                var keep = selected; items = items.Take(4).Concat(extra).Concat(items.Skip(4)).Take(9).ToList(); selected = Math.Min(keep, items.Count - 1); Draw();
            }
            catch (Exception ex) when (ex is OperationCanceledException || ex is System.Net.Http.HttpRequestException || ex is Newtonsoft.Json.JsonException) { }
        }

        void Draw()
        {
            list.Children.Clear(); items = items.Take(9).ToList();
            for (var n = 0; n < items.Count; n++)
            {
                var i = items[n]; var idx = n; var g = new Grid { ColumnDefinitions = { new ColumnDefinition { Width = new GridLength(28) }, new ColumnDefinition { Width = GridLength.Auto }, new ColumnDefinition() } };
                var fav = i.Kind == "search" ? null : Favicons.Get(i.Url); FrameworkElement ic = fav != null ? (FrameworkElement)new Image { Source = fav, Width = 16, Height = 16, HorizontalAlignment = HorizontalAlignment.Left } : Ui.Icon(i.Kind == "search" ? "search" : i.Kind == "history" ? "clock" : i.Kind == "bookmark" ? "star" : i.Kind == "tab" ? "app-window" : "globe", 15, "Text2"); ic.HorizontalAlignment = HorizontalAlignment.Left;
                var a = new TextBlock { Text = i.Text, FontSize = 13.5, TextTrimming = TextTrimming.CharacterEllipsis, MaxWidth = Math.Max(120, ActualWidth * .6), VerticalAlignment = VerticalAlignment.Center }.Res(TextBlock.ForegroundProperty, "Text");
                var b = new TextBlock { Text = i.Detail, FontSize = 12.5, Margin = new Thickness(10, 0, 0, 0), TextTrimming = TextTrimming.CharacterEllipsis, VerticalAlignment = VerticalAlignment.Center }.Res(TextBlock.ForegroundProperty, i.Kind == "tab" ? "AccentText" : "Text2");
                SetColumn(a, 1); SetColumn(b, 2); g.Children.Add(ic); g.Children.Add(a); g.Children.Add(b);
                var row = new Border { Child = g, Height = 36, Padding = new Thickness(10, 0, 10, 0), CornerRadius = new CornerRadius(9), Background = Brushes.Transparent, Cursor = Cursors.Hand }; AutomationProperties.SetName(row, i.Text);
                row.MouseEnter += (s, e) => { if (selected != idx) row.SetResourceReference(Border.BackgroundProperty, "Hover"); }; row.MouseLeave += (s, e) => Mark(); row.PreviewMouseLeftButtonDown += (s, e) => { Pick(i, Keyboard.Modifiers == ModifierKeys.Control); e.Handled = true; };
                list.Children.Add(row);
            }
            Mark(); card.Width = ActualWidth; popup.IsOpen = items.Count > 0 && box.IsKeyboardFocused;
        }
        void Mark() { for (var n = 0; n < list.Children.Count; n++) { var b = (Border)list.Children[n]; if (n == selected) b.SetResourceReference(Border.BackgroundProperty, "Press"); else b.Background = Brushes.Transparent; } }
        void Close() { popup.IsOpen = false; items.Clear(); selected = -1; }

        void OnKey(object s, KeyEventArgs e)
        {
            var key = e.Key == Key.System ? e.SystemKey : e.Key; noComplete = key == Key.Back || key == Key.Delete;
            switch (key)
            {
                case Key.Down: case Key.Up:
                    if (!popup.IsOpen) { if (box.Text != "" && key == Key.Down) { typed = ""; OnText(); } e.Handled = true; return; }
                    selected = (selected + (key == Key.Down ? 1 : -1) + items.Count) % items.Count; Mark(); var it = items[selected]; SetText(it.Kind == "search" ? it.Text : selected == 0 ? it.Text : Omnibox.Display(it.Url)); box.CaretIndex = box.Text.Length; e.Handled = true; return;
                case Key.Delete when Keyboard.Modifiers == ModifierKeys.Shift && popup.IsOpen && selected >= 0 && items[selected].FromHistory:
                    History.DeleteUrl(items[selected].Url); items.RemoveAt(selected); selected = Math.Min(selected, items.Count - 1); Draw(); e.Handled = true; return;
                case Key.Escape:
                    e.Handled = true; if (popup.IsOpen) { Close(); SetText(FullUrl()); typed = box.Text; box.SelectAll(); } else window.FocusPage(); return;
                case Key.Enter:
                    e.Handled = true; var newTab = Keyboard.Modifiers.HasFlag(ModifierKeys.Alt); if (box.Text.Trim() == "") return;
                    if (Keyboard.Modifiers.HasFlag(ModifierKeys.Control)) { Go(Omnibox.Resolve(typed, true), newTab); return; }
                    if (popup.IsOpen && selected > 0) { Pick(items[selected], newTab); return; }
                    if (popup.IsOpen && selected == 0 && items[0].Kind == "go" && items[0].Text == box.Text) { Go(new OmniResult { Url = items[0].Url }, newTab); return; }
                    Go(Omnibox.Resolve(box.Text), newTab); return;
            }
        }

        void Pick(Suggestion i, bool newTab)
        {
            if (i.Kind == "tab") { var t = window.Tabs.FirstOrDefault(x => x.Id == i.TabId); if (t != null) { Close(); window.Activate(t); window.FocusPage(); return; } }
            Go(i.Kind == "go" ? Omnibox.Resolve(i.Url) : new OmniResult { Url = i.Url, IsSearch = i.Kind == "search" }, newTab);
        }

        void Go(OmniResult r, bool newTab)
        {
            Close(); if (newTab) window.OpenTab(r.Url, true); else window.ActiveTab.Navigate(r, true);
            window.FocusPage();
        }
    }

    /// <summary>
    /// The loading line: a thin ray under the toolbar with a small star at its head. WebView2 doesn't report real progress,
    /// so it only ever says "working" and "done".
    /// </summary>
    sealed class Starline : Canvas
    {
        readonly Rectangle ray; readonly Path head; bool on;
        public Starline()
        {
            Height = 2; IsHitTestVisible = false; Opacity = 0; ray = new Rectangle { Height = 2, Width = 0 }.Res(Shape.FillProperty, "Accent"); head = Ui.Star(10); SetTop(head, -4); Children.Add(ray); Children.Add(head);
            ray.SizeChanged += (s, e) => SetLeft(head, ray.ActualWidth - 6);
        }
        public void Set(bool loading)
        {
            if (loading == on) return; on = loading;
            if (loading)
            {
                BeginAnimation(OpacityProperty, null); Opacity = 1; ray.BeginAnimation(WidthProperty, null); ray.Width = 0; if (!Ui.Motion) { ray.Width = ActualWidth * .6; return; }
                var a = new DoubleAnimation(0, Math.Max(10, ActualWidth * .86), TimeSpan.FromSeconds(7)) { EasingFunction = new ExponentialEase { Exponent = 6, EasingMode = EasingMode.EaseOut } }; Timeline.SetDesiredFrameRate(a, 40); ray.BeginAnimation(WidthProperty, a);
            }
            else { var w = ray.ActualWidth; ray.BeginAnimation(WidthProperty, null); ray.Width = w; ray.Animate(WidthProperty, ActualWidth, 160, () => { if (!on) this.Animate(OpacityProperty, 0, 220); }); }
        }
    }
}
