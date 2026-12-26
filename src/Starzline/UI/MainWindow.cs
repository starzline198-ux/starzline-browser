using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Shapes;
using System.Windows.Shell;
using System.Windows.Threading;
using Starzline.Core;
using Starzline.Engine;
using Starzline.Memory;

namespace Starzline.UI
{
    /// <summary>One browser window: its layout, its tabs, and what each command does.</summary>
    sealed partial class MainWindow : Window
    {
        public readonly bool Private;
        public readonly List<BrowserTab> Tabs = new List<BrowserTab>();
        public BrowserTab ActiveTab { get; private set; }
        public IntPtr Handle { get; private set; }
        public ResourceDictionary ThemeResources { get; private set; }

        readonly Grid root = new Grid(), top = new Grid(), content = new Grid(), body = new Grid(); readonly RowDefinition tabRow = new RowDefinition(), toolRow = new RowDefinition();
        readonly Border toolbar; readonly TabStrip strip; readonly AddressBar address; readonly Starline starline; readonly BookmarkBar marks; readonly StackPanel prompts = new StackPanel(); readonly Grid notice = new Grid();
        readonly Border side = new Border { Width = 0 }; readonly Button back, forward, reload, home, downloadsButton, orb, menuButton, maxButton; readonly Path reloadIcon, maxIcon; readonly StackPanel captions; readonly Button plus; readonly ColumnDefinition stripCol = new ColumnDefinition { Width = GridLength.Auto };
        readonly Stack<(SavedTab tab, int index)> closed = new Stack<(SavedTab, int)>();
        bool pageFull, full, webHadFocus, closing; Rect before; WindowState beforeState; WindowChrome chrome;

        public MainWindow(bool isPrivate)
        {
            Private = isPrivate; Title = isPrivate ? "Starzline (Private)" : "Starzline"; MinWidth = 420; MinHeight = 320; UseLayoutRounding = true; SnapsToDevicePixels = true;
            ThemeResources = Theme.Build(isPrivate); Resources.MergedDictionaries.Add(ThemeResources);
            Icon = System.Windows.Media.Imaging.BitmapFrame.Create(new Uri("pack://application:,,,/Assets/" + (isPrivate ? "private" : "starzline") + ".ico"));
            SetResourceReference(FontFamilyProperty, "UiFont"); Background = frameBrush; SetResourceReference(ForegroundProperty, "Text"); FontSize = 13; TextOptions.SetTextFormattingMode(this, TextFormattingMode.Ideal);
            chrome = new WindowChrome { CaptionHeight = 42, ResizeBorderThickness = new Thickness(6), GlassFrameThickness = new Thickness(0, 1, 0, 0), CornerRadius = new CornerRadius(0), UseAeroCaptionButtons = false, NonClientFrameEdges = NonClientFrameEdges.Left | NonClientFrameEdges.Right | NonClientFrameEdges.Bottom };
            WindowChrome.SetWindowChrome(this, chrome); Place();

            // --- tab row
            strip = new TabStrip(this); plus = Tool("plus", "New tab", () => Run("newTab"), "newTab"); plus.Width = 30; plus.Height = 28; plus.Margin = new Thickness(5, 0, 0, 0);
            var search = Tool("chevron-down", "Search tabs", () => Run("searchTabs"), "searchTabs"); search.Width = 30; search.Height = 28; tabSearch = search;
            maxIcon = new Path { Data = Geometry.Parse("M0.5,0.5 H9.5 V9.5 H0.5 Z"), StrokeThickness = 1, Width = 10, Height = 10 }.Res(Shape.StrokeProperty, "Text"); maxButton = Caption(maxIcon, "Maximize", () => WindowState = WindowState == WindowState.Maximized ? WindowState.Normal : WindowState.Maximized);
            captions = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Top, Children = {
                Caption(new Path { Data = Geometry.Parse("M0,5.5 H10"), StrokeThickness = 1, Width = 10, Height = 10 }.Res(Shape.StrokeProperty, "Text"), "Minimize", () => WindowState = WindowState.Minimized), maxButton,
                Caption(new Path { Data = Geometry.Parse("M0.5,0.5 L9.5,9.5 M9.5,0.5 L0.5,9.5"), StrokeThickness = 1.1, Width = 10, Height = 10 }.Res(Shape.StrokeProperty, "Text"), "Close", Close, true) } };
            var tabs = new Grid { Margin = new Thickness(8, 0, 0, 0), ColumnDefinitions = { stripCol, new ColumnDefinition { Width = GridLength.Auto }, new ColumnDefinition(), new ColumnDefinition { Width = GridLength.Auto }, new ColumnDefinition { Width = GridLength.Auto } } };
            var badge = new Border { Visibility = isPrivate ? Visibility.Visible : Visibility.Collapsed, CornerRadius = new CornerRadius(9), Height = 26, Padding = new Thickness(9, 0, 11, 0), Margin = new Thickness(6, 0, 6, 0), VerticalAlignment = VerticalAlignment.Center, Child = new StackPanel { Orientation = Orientation.Horizontal, Children = { Ui.Icon("eye-off", 14, "Accent"), new TextBlock { Text = "Private", Margin = new Thickness(7, 0, 0, 0), FontSize = 12, VerticalAlignment = VerticalAlignment.Center }.Res(TextBlock.ForegroundProperty, "Accent") } } }.Res(Border.BackgroundProperty, "Field");
            var right = new StackPanel { Orientation = Orientation.Horizontal, Children = { badge, search } }; Grid.SetColumn(plus, 1); Grid.SetColumn(right, 3); Grid.SetColumn(captions, 4);
            foreach (UIElement e in new UIElement[] { strip, plus, right, captions }) { WindowChrome.SetIsHitTestVisibleInChrome(e, true); tabs.Children.Add(e); }
            void FitStrip() { var room = Math.Max(60, tabs.ActualWidth - right.ActualWidth - captions.ActualWidth - plus.ActualWidth - 50); var want = Tabs.Count(t => t.Pinned) * 45 + Tabs.Count(t => !t.Pinned) * (strip.HeldWidth > 0 ? strip.HeldWidth + 3 : 231); strip.Width = Math.Min(room, Math.Max(want, 60)); }
            tabs.SizeChanged += (s, e) => FitStrip(); right.SizeChanged += (s, e) => FitStrip(); fitStrip = FitStrip; strip.Released += FitStrip;

            // --- toolbar
            back = Tool("arrow-left", "Back", () => Run("back"), "back"); forward = Tool("arrow-right", "Forward", () => Run("forward"), "forward"); reload = Tool("rotate-cw", "Reload", () => Run(ActiveTab.Loading ? "stop" : "reload"), "reload"); reloadIcon = (Path)reload.Content; home = Tool("house", "Home", () => Run("home"), "home");
            back.MouseRightButtonUp += (s, e) => { }; address = new AddressBar(this) { Margin = new Thickness(6, 0, 6, 0) };
            var ext = Tool("puzzle", "Extensions", () => OpenInternal("extensions")); downloadsButton = Tool("download", "Downloads", () => ShowDownloads(), "downloads"); orb = Tool("bot", "Orb assistant", () => Run("assistant"), "assistant"); orb.Content = new OrbFace(19); var gear = Tool("settings", "Settings", () => OpenInternal("settings")); menuButton = Tool("ellipsis-vertical", "Menu", ShowMainMenu);
            AutomationProperties.SetAutomationId(menuButton, "Menu");
            var tools = new Grid { Margin = new Thickness(6, 0, 6, 0), ColumnDefinitions = { new ColumnDefinition { Width = GridLength.Auto }, new ColumnDefinition(), new ColumnDefinition { Width = GridLength.Auto } } };
            var left = new StackPanel { Orientation = Orientation.Horizontal, Children = { back, forward, reload, home } }; var rightTools = new StackPanel { Orientation = Orientation.Horizontal, Children = { downloadsButton, orb, ext, gear, menuButton } }; foreach (UIElement b in left.Children) ((FrameworkElement)b).VerticalAlignment = VerticalAlignment.Center; foreach (UIElement b in rightTools.Children) ((FrameworkElement)b).VerticalAlignment = VerticalAlignment.Center;
            Grid.SetColumn(address, 1); Grid.SetColumn(rightTools, 2); tools.Children.Add(left); tools.Children.Add(address); tools.Children.Add(rightTools);
            tools.SizeChanged += (s, e) => { var narrow = e.NewSize.Width < 620; ext.Visibility = gear.Visibility = narrow ? Visibility.Collapsed : Visibility.Visible; };
            starline = new Starline { VerticalAlignment = VerticalAlignment.Bottom }; toolbar = new Border { CornerRadius = new CornerRadius(12, 12, 0, 0), Child = new Grid { Children = { tools, starline } } }.Res(Border.BackgroundProperty, "Surface");
            marks = new BookmarkBar(this); var under = new StackPanel { Children = { marks, prompts } }; under.SetResourceReference(System.Windows.Controls.Panel.BackgroundProperty, "Surface");

            top.RowDefinitions.Add(tabRow); top.RowDefinitions.Add(toolRow); top.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto }); Grid.SetRow(toolbar, 1); Grid.SetRow(under, 2); top.Children.Add(tabs); top.Children.Add(toolbar); top.Children.Add(under);
            content.SetResourceReference(System.Windows.Controls.Panel.BackgroundProperty, "Surface"); content.Children.Add(notice); content.SizeChanged += (s, e) => PlaceAll();
            side.SetResourceReference(Border.BackgroundProperty, "Surface"); body.ColumnDefinitions.Add(new ColumnDefinition()); body.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto }); Grid.SetColumn(side, 1); body.Children.Add(content); body.Children.Add(side);
            root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto }); root.RowDefinitions.Add(new RowDefinition()); Grid.SetRow(body, 1); root.Children.Add(top); root.Children.Add(body); Content = root; Density();

            SourceInitialized += (s, e) => { Handle = new WindowInteropHelper(this).Handle; HwndSource.FromHwnd(Handle).AddHook(Hook); Frame(true); };
            StateChanged += (s, e) => OnState(); LocationChanged += (s, e) => { try { ActiveTab?.Controller?.NotifyParentWindowPositionChanged(); } catch { } SavePlace(); }; SizeChanged += (s, e) => SavePlace();
            PreviewKeyDown += OnKey; Activated += (s, e) => { App.LastActive = this; if (webHadFocus) Dispatcher.BeginInvoke((Action)FocusPage, DispatcherPriority.Input); }; Deactivated += (s, e) => webHadFocus = !IsKeyboardFocusWithin && !address.HasFocus;
            Closing += OnClosing; Theme.Changed += OnTheme; Settings.Changed += OnSetting; Bookmarks.Changed += OnMarks; Downloads.Changed += OnDownloads; OnDownloads();
        }

        Action fitStrip; readonly Button tabSearch;

        Button Tool(string icon, string name, Action run, string command = null)
        {
            var b = new Button { Content = Ui.Icon(icon, 17), Focusable = true, Margin = new Thickness(1, 0, 1, 0) }.Res(StyleProperty, "IconButton"); AutomationProperties.SetName(b, name); b.Click += (s, e) => run();
            b.ToolTipOpening += (s, e) => { }; b.ToolTip = command == null || string.IsNullOrEmpty(Commands.KeysFor(command)) ? name : name + " (" + Menus.Pretty(Commands.KeysFor(command)) + ")"; ToolTipService.SetPlacement(b, System.Windows.Controls.Primitives.PlacementMode.Bottom); return b;
        }
        Button Caption(Path icon, string name, Action run, bool isClose = false)
        {
            var b = new Button { Content = icon, Width = 45, Height = 34, Focusable = false }; AutomationProperties.SetName(b, name); b.Click += (s, e) => run();
            var plate = new FrameworkElementFactory(typeof(Border)); plate.SetValue(Border.BackgroundProperty, new TemplateBindingExtension(BackgroundProperty)); var cp = new FrameworkElementFactory(typeof(ContentPresenter)); cp.SetValue(HorizontalAlignmentProperty, HorizontalAlignment.Center); cp.SetValue(VerticalAlignmentProperty, VerticalAlignment.Center); plate.AppendChild(cp); b.Template = new ControlTemplate(typeof(Button)) { VisualTree = plate }; b.Background = Brushes.Transparent;
            b.MouseEnter += (s, e) => CaptionHover(b, true, isClose); b.MouseLeave += (s, e) => CaptionHover(b, false, isClose); return b;
        }
        static void CaptionHover(Button b, bool on, bool isClose)
        {
            if (!on) b.Background = Brushes.Transparent; else if (isClose) b.Background = new SolidColorBrush(Color.FromRgb(0xC4, 0x2B, 0x1C)); else b.SetResourceReference(BackgroundProperty, "Hover");
            if (isClose) { if (on) ((Path)b.Content).Stroke = Brushes.White; else ((Path)b.Content).SetResourceReference(Shape.StrokeProperty, "Text"); }
        }

        void Density()
        {
            var c = Settings.Current.density == "compact"; tabRow.Height = new GridLength(c ? 38 : 42); toolRow.Height = new GridLength(c ? 38 : 44); chrome.CaptionHeight = c ? 38 : 42; address.SetHeight(); home.Visibility = Settings.Current.showHome ? Visibility.Visible : Visibility.Collapsed; orb.Visibility = Settings.Current.aiButton && !Private ? Visibility.Visible : Visibility.Collapsed;
            toolbar.CornerRadius = new CornerRadius(12, 12, 0, 0);
        }

        // ---------- window placement and frame ----------

        void Place()
        {
            // Never larger than the screen, and never with the title bar out of reach: high display scaling leaves less room than it seems.
            var w = Settings.Current.window; var work = SystemParameters.WorkArea; Width = Math.Max(MinWidth, Math.Min(1240, work.Width * .94)); Height = Math.Max(MinHeight, Math.Min(820, work.Height * .92));
            WindowStartupLocation = WindowStartupLocation.Manual; Left = work.Left + Math.Max(0, (work.Width - Width) / 2); Top = work.Top + Math.Max(0, (work.Height - Height) / 2); if (w == null || w.Length < 5) return;
            var offset = App.Windows.Count * 28; var screen = new Rect(SystemParameters.VirtualScreenLeft, SystemParameters.VirtualScreenTop, SystemParameters.VirtualScreenWidth, SystemParameters.VirtualScreenHeight);
            var r = new Rect(w[0] + offset, w[1] + offset, Math.Max(MinWidth, Math.Min(w[2], screen.Width)), Math.Max(MinHeight, Math.Min(w[3], screen.Height)));
            var grip = Rect.Intersect(screen, new Rect(r.X, r.Y, r.Width, 40)); // the part you drag, and where the buttons are
            if (grip.IsEmpty || grip.Width < 200 || r.Y < screen.Top) { r.X = Math.Max(screen.Left, Math.Min(r.X, screen.Right - r.Width)); r.Y = Math.Max(screen.Top, Math.Min(r.Y, screen.Bottom - Math.Min(r.Height, screen.Height))); }
            Left = r.X; Top = r.Y; Width = r.Width; Height = r.Height; if (w[4] == 1) Loaded += (s, e) => WindowState = WindowState.Maximized;
        }
        void SavePlace() { if (!IsLoaded || full || WindowState == WindowState.Minimized || Private) return; var b = RestoreBounds; if (b.IsEmpty || double.IsInfinity(b.Width)) return; Settings.Current.window = new[] { b.X, b.Y, b.Width, b.Height, WindowState == WindowState.Maximized ? 1 : 0 }; Settings.Touch("window"); }
        readonly SolidColorBrush frameBrush = new SolidColorBrush(Colors.Transparent); Color frameNow;
        /// <summary>Colours the window frame, leaning towards the colour of the site in front.</summary>
        void Frame(bool instant = false)
        {
            if (Handle == IntPtr.Zero) return; var c = Theme.FrameColor(Private); var dark = Private || Theme.IsDark; var site = Settings.Current.siteTint && !Private && ActiveTab != null && !ActiveTab.IsInternal ? Theme.Dominant(ActiveTab.Icon) : null;
            if (site is Color s) c = Theme.Blend(c, s, dark ? .26 : .3); if (c == frameNow) return; frameNow = c; Native.DarkFrame(Handle, dark); Native.BorderColor(Handle, c);
            if (instant || !Ui.Motion) { frameBrush.BeginAnimation(SolidColorBrush.ColorProperty, null); frameBrush.Color = c; return; }
            var a = new System.Windows.Media.Animation.ColorAnimation(c, TimeSpan.FromMilliseconds(320)); System.Windows.Media.Animation.Timeline.SetDesiredFrameRate(a, 40); frameBrush.BeginAnimation(SolidColorBrush.ColorProperty, a);
        }

        void OnState()
        {
            var max = WindowState == WindowState.Maximized && !full; maxIcon.Data = Geometry.Parse(max ? "M2.5,2.5 V0.5 H9.5 V7.5 H7.5 M0.5,2.5 H7.5 V9.5 H0.5 Z" : "M0.5,0.5 H9.5 V9.5 H0.5 Z"); AutomationProperties.SetName(maxButton, max ? "Restore" : "Maximize");
            // a maximized window's top edge sits just off screen, so bring the content back into view
            root.Margin = max ? new Thickness(0, SystemParameters.WindowResizeBorderThickness.Top + SystemParameters.FixedFrameHorizontalBorderHeight, 0, 0) : new Thickness(0);
            if (ActiveTab?.Core != null) try { var min = WindowState == WindowState.Minimized; ActiveTab.Controller.IsVisible = !min; ActiveTab.Core.MemoryUsageTargetLevel = min ? Microsoft.Web.WebView2.Core.CoreWebView2MemoryUsageTargetLevel.Low : Microsoft.Web.WebView2.Core.CoreWebView2MemoryUsageTargetLevel.Normal; } catch { }
            SavePlace();
        }

        IntPtr Hook(IntPtr h, int msg, IntPtr w, IntPtr l, ref bool handled)
        {
            // tells Windows 11 where the maximize button is, so its snap layouts appear
            const int NCHITTEST = 0x84, NCLDOWN = 0xA1, NCLUP = 0xA2, NCLEAVE = 0x2A2, MAXBUTTON = 9;
            if (msg == NCHITTEST && !full && captions.IsVisible)
            {
                try { var v = l.ToInt64(); var p = maxButton.PointFromScreen(new Point((short)(v & 0xFFFF), (short)((v >> 16) & 0xFFFF))); var over = p.X >= 0 && p.Y >= 0 && p.X < maxButton.ActualWidth && p.Y < maxButton.ActualHeight; CaptionHover(maxButton, over, false); if (over) { handled = true; return new IntPtr(MAXBUTTON); } } catch (InvalidOperationException) { }
            }
            else if (msg == NCLDOWN && w.ToInt32() == MAXBUTTON) { handled = true; }
            else if (msg == NCLUP && w.ToInt32() == MAXBUTTON) { handled = true; WindowState = WindowState == WindowState.Maximized ? WindowState.Normal : WindowState.Maximized; }
            else if (msg == NCLEAVE) CaptionHover(maxButton, false, false);
            return IntPtr.Zero;
        }

        public void SetPageFullscreen(bool on) { pageFull = on; Fullscreen(on || full && !pageFullOnly); pageFullOnly = on && !wasFull; }
        bool pageFullOnly, wasFull;
        void Fullscreen(bool on)
        {
            if (on == full) { ApplyFull(); return; }
            wasFull = full; full = on;
            if (on)
            {
                beforeState = WindowState; before = RestoreBounds; if (WindowState == WindowState.Maximized) WindowState = WindowState.Normal;
                WindowChrome.SetWindowChrome(this, null); WindowStyle = WindowStyle.None; ResizeMode = ResizeMode.NoResize; ApplyFull();
                var i = new Native.MONITORINFO { size = 40 }; Native.GetMonitorInfo(Native.MonitorFromWindow(Handle, 2), ref i); Native.SetWindowPos(Handle, new IntPtr(-1), i.monitor.L, i.monitor.T, i.monitor.R - i.monitor.L, i.monitor.B - i.monitor.T, 0x20);
            }
            else
            {
                WindowStyle = WindowStyle.SingleBorderWindow; ResizeMode = ResizeMode.CanResize; WindowChrome.SetWindowChrome(this, chrome); Native.SetWindowPos(Handle, new IntPtr(-2), 0, 0, 0, 0, 0x23); ApplyFull();
                Left = before.X; Top = before.Y; Width = before.Width; Height = before.Height; WindowState = beforeState; Frame();
            }
            OnState();
        }
        void ApplyFull() { top.Visibility = full ? Visibility.Collapsed : Visibility.Visible; if (full) side.Visibility = Visibility.Collapsed; else side.Visibility = Visibility.Visible; root.UpdateLayout(); PlaceAll(); }

        // ---------- web view placement ----------

        public void PlaceWebView(BrowserTab t)
        {
            if (t.Controller == null || content.ActualWidth < 1 || Handle == IntPtr.Zero) return;
            try { var d = VisualTreeHelper.GetDpi(this); var p = content.TranslatePoint(new Point(0, 0), root); p.X += root.Margin.Left; p.Y += root.Margin.Top; t.Controller.Bounds = new System.Drawing.Rectangle((int)Math.Round(p.X * d.DpiScaleX), (int)Math.Round(p.Y * d.DpiScaleY), (int)Math.Round(content.ActualWidth * d.DpiScaleX), (int)Math.Round(content.ActualHeight * d.DpiScaleY)); }
            catch (Exception ex) when (ex is InvalidOperationException || ex is System.Runtime.InteropServices.COMException) { }
        }
        // hidden tabs are resized when shown, so dragging the window edge only costs one page's layout
        void PlaceAll() { if (ActiveTab != null) PlaceWebView(ActiveTab); }

        // ---------- tabs ----------

        /// <param name="url">Null leaves the tab empty, for a page that is opening a window itself.</param>
        public BrowserTab OpenTab(string url, bool activate, BrowserTab opener = null, SavedTab saved = null, int at = -1)
        {
            var t = new BrowserTab(this, Private); if (saved != null) t.Restore(saved); else if (url != null) t.Url = url;
            if (at < 0) at = opener != null ? Tabs.IndexOf(opener) + 1 + Tabs.Skip(Tabs.IndexOf(opener) + 1).TakeWhile(x => x.OpenedByPage).Count() : Tabs.Count;
            at = Math.Max(Tabs.Count(x => x.Pinned) - (t.Pinned ? 1 : 0), Math.Min(at, Tabs.Count)); if (at < 0) at = 0; Tabs.Insert(at, t); if (opener != null) t.OpenedByPage = true;
            t.Changed += OnTab; fitStrip(); strip.Add(t);
            if (activate) Activate(t); else if (url != null) Load(t);
            Session.Changed(); TabLifecycle.Wake(); return t;
        }

        async void Load(BrowserTab t) { try { await t.EnsureAsync(); TabLifecycle.Wake(); } catch (Exception ex) { EngineFailed(ex); } }

        public void Activate(BrowserTab t)
        {
            if (t == null || !Tabs.Contains(t)) return; var old = ActiveTab; if (old == t && t.Core != null) { t.Show(); return; }
            ActiveTab = t; PlaceWebView(t); if (t.Core != null) t.Show(); else if (t.State != TabState.Crashed && t.Url != "") Load(t);
            if (old != null && old != t) old.Hide();
            foreach (var x in Tabs) if (x != t && x != old) { /* others are unaffected */ }
            if (old != null) strip.Update(old); strip.Update(t); strip.Arrange(150, t); Reflect(); Session.Changed(); TabLifecycle.Wake(); AssistantTabChanged();
            if (pageFull) SetPageFullscreen(false);
        }

        public void CloseTab(BrowserTab t, bool byMouse = false)
        {
            var i = Tabs.IndexOf(t); if (i < 0) return;
            if (Tabs.Count == 1) { Remember(t, i); Close(); return; }
            Remember(t, i); if (ActiveTab == t) { var next = t.OpenedByPage && i > 0 ? Tabs[i - 1] : i + 1 < Tabs.Count ? Tabs[i + 1] : Tabs[i - 1]; Tabs.RemoveAt(i); Activate(next); } else Tabs.RemoveAt(i);
            t.Changed -= OnTab; strip.Remove(t, byMouse); fitStrip(); // the + button follows the last tab
            if (t.ActiveDownloads > 0) { t.Hide(); orphans.Add(t); } else t.Dispose(); // a closed tab's download carries on
            Session.Changed();
        }
        readonly List<BrowserTab> orphans = new List<BrowserTab>();
        void Remember(BrowserTab t, int i) { if (Omnibox.IsWebUrl(t.Url) || t.Url.StartsWith("file:")) { closed.Push((t.Save(), i)); } }
        public void DownloadFinished(BrowserTab t) { if (t.ActiveDownloads == 0 && orphans.Remove(t)) Dispatcher.BeginInvoke((Action)t.Dispose); }
        public void DownloadStarted(BrowserTab t)
        {
            downloadsButton.Visibility = Visibility.Visible; ShowDownloads();
            if (t.OpenedByPage && (t.Url == "" || t.Url == "about:blank") && Tabs.Count > 1) CloseTab(t); // a link that opened a tab only to download
        }

        void OnTab(BrowserTab t) { strip.Update(t); if (t == ActiveTab) Reflect(); }

        /// <summary>Brings the toolbar in line with the active tab.</summary>
        void Reflect()
        {
            var t = ActiveTab; if (t == null) return; Title = t.DisplayTitle + (Private ? " - Starzline (Private)" : " - Starzline");
            back.IsEnabled = t.CanGoBack; forward.IsEnabled = t.CanGoForward; reloadIcon.SetIcon(t.Loading ? "x" : "rotate-cw"); AutomationProperties.SetName(reload, t.Loading ? "Stop" : "Reload"); starline.Set(t.Loading); address.Refresh();
            marks.Visibility = Settings.Current.bookmarkBar == "always" || Settings.Current.bookmarkBar == "newtab" && !Private && (t.Url.StartsWith("starzline://newtab") || t.Url == "") ? Visibility.Visible : Visibility.Collapsed; if (Bookmarks.Root.bar.children.Count == 0) marks.Visibility = Visibility.Collapsed;
            DrawPrompt(t); DrawNotice(t); Frame();
        }

        Prompt drawn;
        void DrawPrompt(BrowserTab t)
        {
            var p = t.Prompts.FirstOrDefault(); if (p == drawn) return; drawn = p; prompts.Children.Clear(); if (p == null) return;
            var row = new DockPanel { Margin = new Thickness(14, 7, 8, 9), LastChildFill = true }; var x = Tool("x", "Dismiss", () => t.Dismiss(p)); x.Width = 28; x.Height = 28; DockPanel.SetDock(x, Dock.Right); row.Children.Add(x);
            foreach (var (label, run, primary) in Enumerable.Reverse(p.Buttons)) { var b = new Button { Content = label, Margin = new Thickness(8, 0, 0, 0) }.Res(StyleProperty, primary ? "PrimaryButton" : "TextButton"); b.Click += (s, e) => { run(); t.Dismiss(p); }; DockPanel.SetDock(b, Dock.Right); row.Children.Add(b); }
            var i = Ui.Icon(p.Icon, 17, "AccentText"); DockPanel.SetDock(i, Dock.Left); row.Children.Add(i); row.Children.Add(new TextBlock { Text = p.Text, Margin = new Thickness(11, 0, 8, 0), VerticalAlignment = VerticalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis, FontSize = 13 }); prompts.Children.Add(row);
        }

        void DrawNotice(BrowserTab t)
        {
            var key = t.State == TabState.Crashed ? "crash" + t.Id : ""; if ((string)notice.Tag == "engine" && t.Core == null || (string)notice.Tag == key) return; notice.Tag = key; notice.Children.Clear(); if (key == "") return;
            Notice("circle-alert", "This page stopped working", "The rest of the browser is fine. Reloading usually fixes it.", "Reload", () => { t.State = TabState.Suspended; Load(t); });
        }
        void Notice(string icon, string title, string text, string button, Action run)
        {
            var b = new Button { Content = button, HorizontalAlignment = HorizontalAlignment.Left, Margin = new Thickness(0, 18, 0, 0) }.Res(StyleProperty, "PrimaryButton"); b.Click += (s, e) => run();
            notice.Children.Add(new StackPanel { Width = 400, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center, Children = { new Border { HorizontalAlignment = HorizontalAlignment.Left, Child = Ui.Icon(icon, 30, "AccentText") }, new TextBlock { Text = title, FontSize = 21, FontWeight = FontWeights.SemiBold, Margin = new Thickness(0, 14, 0, 6) }, new TextBlock { Text = text, TextWrapping = TextWrapping.Wrap, FontSize = 13.5, LineHeight = 21 }.Res(TextBlock.ForegroundProperty, "Text2"), b } });
        }
        public void EngineFailed(Exception ex)
        {
            Log.Error("Engine", ex); notice.Tag = "engine"; notice.Children.Clear();
            if (BrowserEngine.RuntimeVersion() == null) Notice("download", "One part is missing", "Starzline draws pages with Microsoft's WebView2, which isn't installed on this PC. It's a free download from Microsoft.", "Get WebView2", () => Shell.OpenUri("https://go.microsoft.com/fwlink/p/?LinkId=2124703"));
            else Notice("circle-alert", "The page couldn't be opened", ex.Message, "Try again", () => { notice.Tag = ""; notice.Children.Clear(); if (ActiveTab != null) Load(ActiveTab); });
        }
        /// <summary>The engine restarted: reload what's on screen and leave the rest asleep until it's needed.</summary>
        public void EngineLost() { foreach (var t in Tabs) t.EngineLost(); if (ActiveTab != null && !closing) Load(ActiveTab); }

        public void ToggleMute(BrowserTab t) { t.Muted = !t.Muted; if (t.Core != null) t.Core.IsMuted = t.Muted; strip.Update(t); Session.Changed(); }
        public void TogglePin(BrowserTab t) { Tabs.Remove(t); t.Pinned = !t.Pinned; Tabs.Insert(Tabs.Count(x => x.Pinned), t); fitStrip(); strip.Update(t); strip.Arrange(160); Session.Changed(); }
        public async void SuspendTab(BrowserTab t)
        {
            if (t == ActiveTab) { Toast("Switch to another tab first. The one you're using always stays awake."); return; }
            var why = t.BusyReason(true); if (why != null) { Toast(why + ", so it was left running."); return; }
            if (await t.SuspendAsync(true)) { Toast(t.BytesWhenSuspended > 0 ? "Suspended. It was using " + Shell.Size(t.BytesWhenSuspended) + "." : "Suspended."); return; }
            if (t.HasUnsentTyping && Dialog.Show(this, "Suspend this tab?", "You've typed something on “" + t.DisplayTitle + "” that hasn't been sent. Suspending will lose it.", ("Keep it open", false), ("Suspend anyway", true)) == "Suspend anyway") await t.SuspendAsync(true, true);
        }

        public void OpenInternal(string page)
        {
            var url = "starzline://" + page + "/"; var open = Tabs.FirstOrDefault(t => t.Url.StartsWith("starzline://" + page)); if (open != null) { Activate(open); FocusPage(); return; }
            if (ActiveTab != null && (ActiveTab.Url.StartsWith("starzline://newtab") || ActiveTab.Url.StartsWith("starzline://private"))) ActiveTab.Navigate(url); else OpenTab(url, true); FocusPage();
        }
        public string HomeUrl => Settings.Current.homepage == "" ? "starzline://newtab/" : Settings.Current.homepage;

        // ---------- focus and keyboard ----------

        public void WebGotFocus() { webHadFocus = true; CloseFloating(); }
        public void FocusPage() { if (ActiveTab?.Core == null) { Dispatcher.BeginInvoke((Action)(() => ActiveTab?.Focus()), DispatcherPriority.Background); return; } ActiveTab.Focus(); }
        public void FocusChrome(bool fromEnd) { if (fromEnd) menuButton.Focus(); else address.FocusAll(); }
        void OnKey(object s, KeyEventArgs e)
        {
            var key = e.Key == Key.System ? e.SystemKey : e.Key; if (address.HasFocus && key == Key.Escape) return; if (key == Key.Escape && !ActiveTab.Loading) return;
            var c = Commands.Match(key); if (c == null) return; e.Handled = true; Run(c);
        }

        public void Run(string c)
        {
            var t = ActiveTab; if (t == null) return; var i = Tabs.IndexOf(t);
            switch (c)
            {
                case "newTab": OpenTab("starzline://newtab/", true); address.FocusAll(); break;
                case "closeTab": CloseTab(t); break;
                case "closeWindow": Close(); break;
                case "reopenTab": if (closed.Count > 0) { var (st, at) = closed.Pop(); OpenTab(null, true, null, st, at); } else Toast("No recently closed tabs in this window."); break;
                case "newWindow": App.OpenWindow(false); break;
                case "newPrivate": App.OpenWindow(true); break;
                case "nextTab": Activate(Tabs[(i + 1) % Tabs.Count]); FocusPage(); break;
                case "prevTab": Activate(Tabs[(i - 1 + Tabs.Count) % Tabs.Count]); FocusPage(); break;
                case "tabLast": Activate(Tabs[Tabs.Count - 1]); FocusPage(); break;
                case "searchTabs": ShowTabSearch(); break;
                case "focusAddress": if (full) break; Focus(); address.FocusAll(); break;
                case "reload": t.Reload(); break;
                case "hardReload": t.Reload(true); break;
                case "stop": t.Stop(); break;
                case "back": t.GoBack(); break;
                case "forward": t.GoForward(); break;
                case "home": t.Navigate(HomeUrl); break;
                case "bookmark": ShowBookmarkEditor(); break;
                case "bookmarks": OpenInternal("bookmarks"); break;
                case "bookmarkBar": Settings.Set("bookmarkBar", Settings.Current.bookmarkBar == "always" ? "never" : "always"); break;
                case "history": OpenInternal("history"); break;
                case "downloads": OpenInternal("downloads"); break;
                case "memory": OpenInternal("memory"); break;
                case "suspendOthers": SuspendAll(); break;
                case "assistant": ToggleAssistant(); break;
                case "clearData": OpenInternal("settings"); t = ActiveTab; if (t.Url.StartsWith("starzline://settings")) t.Navigate("starzline://settings/#privacy"); break;
                case "fullscreen": Fullscreen(!full); break;
                default: if (c.StartsWith("tab") && int.TryParse(c.Substring(3), out var n) && n <= Tabs.Count) { Activate(Tabs[n - 1]); FocusPage(); } break;
            }
        }
        async void SuspendAll() { var n = await TabLifecycle.SuspendAllAsync(); Toast(n == 0 ? "Nothing to suspend right now." : n == 1 ? "Suspended 1 tab." : "Suspended " + n + " tabs."); }

        // ---------- reacting to changes elsewhere ----------

        void OnTheme()
        {
            var fresh = Theme.Build(Private); Resources.MergedDictionaries.Remove(ThemeResources); ThemeResources = fresh; Resources.MergedDictionaries.Add(fresh); foreach (var p in floating) { p.Resources.MergedDictionaries.Clear(); p.Resources.MergedDictionaries.Add(fresh); } Frame(); strip.UpdateAll();
            var c = Tabs.FirstOrDefault(t => t.Core != null); if (c != null) try { BrowserEngine.ApplySettings(c.Core.Profile, Private); } catch { }
        }
        void OnSetting(string k)
        {
            if (k == "window") return; if (k == "density" || k == "showHome" || k == "aiButton" || k == "tabStyle") { Density(); strip.UpdateAll(); strip.Arrange(0); } if (k == "bookmarkBar" || k == "searchEngine" || k == "siteTint") Reflect();
            if (k == "tracking" || k == "savePasswords" || k == "autofill") { var c = Tabs.FirstOrDefault(t => t.Core != null); if (c != null) BrowserEngine.ApplySettings(c.Core.Profile, Private); }
            if (k.StartsWith("shield") && !Private) { var c = Tabs.FirstOrDefault(t => t.Core != null); if (c != null) Shield.SyncAsync(c.Core.Profile); }
        }
        void OnMarks() { marks.Draw(); Reflect(); }

        void OnClosing(object s, System.ComponentModel.CancelEventArgs e)
        {
            var last = App.Windows.Count == 1; var busy = Tabs.Concat(orphans).Sum(t => t.ActiveDownloads);
            if (busy > 0 && (last || Private) && Dialog.Show(this, "Stop downloading?", (busy == 1 ? "A download is" : busy + " downloads are") + " still running. Closing now will stop " + (busy == 1 ? "it." : "them."), ("Close anyway", false), ("Keep downloading", true)) != "Close anyway") { e.Cancel = true; return; }
            closing = true; CloseFloating(); App.WindowClosing(this); Theme.Changed -= OnTheme; Settings.Changed -= OnSetting; Bookmarks.Changed -= OnMarks; Downloads.Changed -= OnDownloads; CloseAssistant();
            foreach (var t in Tabs.Concat(orphans)) t.Dispose(); Tabs.Clear();
        }
    }
}
