using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Shapes;
using Starzline.Core;
using Starzline.Engine;

namespace Starzline.UI
{
    /// <summary>Lays out, animates and reorders the tabs. The order of MainWindow.Tabs is the order shown.</summary>
    sealed class TabStrip : Canvas
    {
        const double Max = 228, Min = 78, PinnedWidth = 42, Gap = 3;
        readonly MainWindow window; readonly Dictionary<BrowserTab, TabView> views = new Dictionary<BrowserTab, TabView>();
        double scroll, contentWidth, frozenWidth; TabView dragging; double grab, startX; bool moved;
        DateTime movingUntil; public double ContentWidth => contentWidth;
        /// <summary>The width tabs are being held at while the pointer is closing several in a row, or 0.</summary>
        public double HeldWidth => frozenWidth; public event Action Released;
        public event Action LaidOut;

        public TabStrip(MainWindow w)
        {
            window = w; ClipToBounds = true; Background = Brushes.Transparent; AutomationProperties.SetName(this, "Tabs");
            SizeChanged += (s, e) => Arrange(DateTime.UtcNow < movingUntil ? 120 : 0); // don't cut short a tab that is still sliding
            MouseWheel += (s, e) => { scroll -= e.Delta * .6; Arrange(120); e.Handled = true; };
            MouseLeave += (s, e) => { if (frozenWidth > 0) { frozenWidth = 0; Released?.Invoke(); Arrange(160); } };
        }

        // screen readers get the tabs in the order they appear, not the order they were made
        protected override System.Windows.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new StripPeer(this);
        sealed class StripPeer : System.Windows.Automation.Peers.FrameworkElementAutomationPeer
        {
            readonly TabStrip s; public StripPeer(TabStrip s) : base(s) { this.s = s; }
            protected override System.Windows.Automation.Peers.AutomationControlType GetAutomationControlTypeCore() => System.Windows.Automation.Peers.AutomationControlType.Tab;
            protected override string GetNameCore() => "Tabs"; protected override bool IsControlElementCore() => true; protected override bool IsContentElementCore() => true;
            protected override List<System.Windows.Automation.Peers.AutomationPeer> GetChildrenCore() => s.window.Tabs.Where(s.views.ContainsKey).Select(t => CreatePeerForElement(s.views[t])).ToList();
        }

        public void Add(BrowserTab t)
        {
            var v = new TabView(window, t) { Width = 0, Height = ActualHeight > 0 ? ActualHeight : 38 }; views[t] = v; Children.Add(v);
            var i = window.Tabs.IndexOf(t); var prev = i > 0 && views.TryGetValue(window.Tabs[i - 1], out var p) ? GetLeft(p) + p.Width + Gap : 0; SetLeft(v, prev);
            v.MouseLeftButtonDown += Down; v.MouseMove += Move; v.MouseLeftButtonUp += Up; v.LostMouseCapture += (s, e) => EndDrag();
            frozenWidth = 0; Arrange(170, t);
        }

        public void Remove(BrowserTab t, bool byMouse)
        {
            if (!views.TryGetValue(t, out var v)) return; views.Remove(t);
            // closing several in a row shouldn't move the next close button out from under the pointer
            if (byMouse && IsMouseOver) frozenWidth = TabWidth(true);
            v.IsHitTestVisible = false; SetZIndex(v, -1); v.Animate(OpacityProperty, 0, 90); v.Animate(WidthProperty, 0, 150, () => Children.Remove(v)); Arrange(160);
        }

        public void Update(BrowserTab t) { if (views.TryGetValue(t, out var v)) v.Update(); }
        public void UpdateAll() { foreach (var v in views.Values) v.Update(); }

        double TabWidth(bool before = false)
        {
            var pinned = window.Tabs.Count(t => t.Pinned); var n = window.Tabs.Count - pinned + (before ? 1 : 0); if (n <= 0) return Max;
            return Math.Max(Min, Math.Min(Max, (ActualWidth - pinned * (PinnedWidth + Gap)) / n - Gap));
        }

        public void Arrange(int ms, BrowserTab reveal = null)
        { (System.Windows.Automation.Peers.UIElementAutomationPeer.FromElement(this))?.InvalidatePeer();
            if (ActualWidth <= 0) return; if (ms > 0) movingUntil = DateTime.UtcNow.AddMilliseconds(ms); var w = frozenWidth > 0 ? Math.Min(frozenWidth, TabWidth()) : TabWidth(); double x = 0; var spots = new List<(TabView v, double x, double w)>();
            foreach (var t in window.Tabs) { if (!views.TryGetValue(t, out var v)) continue; var tw = t.Pinned ? PinnedWidth : w; spots.Add((v, x, tw)); x += tw + Gap; }
            contentWidth = Math.Max(0, x - Gap); var over = Math.Max(0, contentWidth - ActualWidth);
            if (reveal != null) { var s = spots.FirstOrDefault(q => q.v.Tab == reveal); if (s.v != null) { if (s.x < scroll) scroll = s.x; else if (s.x + s.w > scroll + ActualWidth) scroll = s.x + s.w - ActualWidth; } }
            scroll = Math.Max(0, Math.Min(over, scroll));
            foreach (var (v, vx, vw) in spots) { v.Height = ActualHeight; if (Math.Abs(v.Width - vw) > .1) v.Animate(WidthProperty, vw, ms); if (v != dragging) { var to = vx - scroll; if (Math.Abs(GetLeft(v) - to) > .1 || double.IsNaN(GetLeft(v))) v.Animate(LeftProperty, to, ms); } }
            LaidOut?.Invoke();
        }

        void Down(object s, MouseButtonEventArgs e)
        {
            var v = (TabView)s; if (e.ClickCount > 1) { e.Handled = true; }
            window.Activate(v.Tab); grab = e.GetPosition(v).X; startX = e.GetPosition(this).X; moved = false; dragging = v; v.CaptureMouse(); e.Handled = true;
        }
        void Move(object s, MouseEventArgs e)
        {
            if (dragging == null || e.LeftButton != MouseButtonState.Pressed) return; var x = e.GetPosition(this).X;
            if (!moved && Math.Abs(x - startX) < 5) return; moved = true; SetZIndex(dragging, 10);
            var left = Math.Max(0, Math.Min(ActualWidth - dragging.Width, x - grab)); dragging.BeginAnimation(LeftProperty, null); SetLeft(dragging, left);
            var tabs = window.Tabs; var me = tabs.IndexOf(dragging.Tab); var mid = left + dragging.Width / 2 + scroll; double at = 0; var target = me;
            for (var i = 0; i < tabs.Count; i++) { var w = views[tabs[i]].Width; if (mid >= at && mid < at + w + Gap) { target = i; break; } at += w + Gap; }
            if (target != me && tabs[target].Pinned == dragging.Tab.Pinned) { tabs.RemoveAt(me); tabs.Insert(target, dragging.Tab); Arrange(140); Session.Changed(); }
        }
        void Up(object s, MouseButtonEventArgs e) { ((TabView)s).ReleaseMouseCapture(); e.Handled = true; }
        void EndDrag() { if (dragging == null) return; SetZIndex(dragging, 0); dragging = null; Arrange(140); }
    }

    /// <summary>One tab.</summary>
    sealed class TabView : Grid
    {
        public readonly BrowserTab Tab; readonly MainWindow window;
        readonly Border plate, hover; readonly Path feet; readonly Image icon; readonly Grid iconBox; readonly TextBlock title; readonly Button close, sound; readonly Path fallback, soundIcon; readonly Path spinner; readonly Ellipse asleep;
        string tipFor; bool spinning;

        public TabView(MainWindow w, BrowserTab t)
        {
            window = w; Tab = t; Background = Brushes.Transparent; ClipToBounds = false;
            plate = new Border { Opacity = 0, Effect = new System.Windows.Media.Effects.DropShadowEffect { BlurRadius = 9, ShadowDepth = 1.5, Direction = 270, Opacity = .26 } }.Res(Border.BackgroundProperty, "Surface"); hover = new Border { Opacity = 0 }.Res(Border.BackgroundProperty, "Hover");
            feet = new Path { Visibility = Visibility.Collapsed, VerticalAlignment = VerticalAlignment.Bottom, Height = 8, Margin = new Thickness(-8, 0, -8, 0), Stretch = Stretch.None }.Res(Shape.FillProperty, "Surface");
            iconBox = new Grid { Width = 16, Height = 16, Margin = new Thickness(11, 0, 8, 0), HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Center };
            icon = new Image { Width = 16, Height = 16 }; RenderOptions.SetBitmapScalingMode(icon, BitmapScalingMode.HighQuality);
            fallback = Ui.Icon("globe", 15, "Text2");
            spinner = new Path { Data = Geometry.Parse("M8 1.5 A6.5 6.5 0 0 1 14.5 8"), StrokeThickness = 2, StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round, Width = 16, Height = 16, RenderTransformOrigin = new Point(.5, .5), RenderTransform = new RotateTransform(), Visibility = Visibility.Collapsed }.Res(Shape.StrokeProperty, "Accent");
            asleep = new Ellipse { Width = 7, Height = 7, StrokeThickness = 1.5, HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Bottom, Margin = new Thickness(0, 0, -3, -3), Visibility = Visibility.Collapsed }.Res(Shape.FillProperty, "Text2").Res(Shape.StrokeProperty, "Frame");
            iconBox.Children.Add(fallback); iconBox.Children.Add(icon); iconBox.Children.Add(spinner); iconBox.Children.Add(asleep);
            title = new TextBlock { FontSize = 12.5, VerticalAlignment = VerticalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis, Margin = new Thickness(35, 0, 30, 0) }.Res(TextBlock.ForegroundProperty, "Text");
            close = Small("x", "Close tab"); close.Click += (s, e) => window.CloseTab(Tab, true);
            sound = Small("volume-2", "Mute tab"); soundIcon = (Path)sound.Content; sound.Click += (s, e) => window.ToggleMute(Tab);
            Children.Add(feet); Children.Add(plate); Children.Add(hover); Children.Add(iconBox); Children.Add(title); Children.Add(sound); Children.Add(close);
            MouseEnter += (s, e) => { Tip(); Update(); }; MouseLeave += (s, e) => Update();
            MouseDown += (s, e) => { if (e.ChangedButton == MouseButton.Middle) { window.CloseTab(Tab, true); e.Handled = true; } };
            MouseRightButtonUp += (s, e) => { window.TabMenu(Tab).IsOpen = true; e.Handled = true; };
            SizeChanged += (s, e) => { if (Active && Settings.Current.tabStyle == "attached") Feet(); };
            Update();
        }

        Button Small(string ic, string name)
        {
            var b = new Button { Content = Ui.Icon(ic, 13), Width = 20, Height = 20, HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 0, 7, 0), Focusable = false }.Res(StyleProperty, "IconButton");
            AutomationProperties.SetName(b, name); return b;
        }

        bool Active => window.ActiveTab == Tab;

        void Feet()
        {
            var w = ActualWidth; if (w < 20) return;
            feet.Data = Geometry.Parse(FormattableString.Invariant($"M0 8 A8 8 0 0 0 8 0 H{w + 8} A8 8 0 0 0 {w + 16} 8 Z"));
        }

        public void Update()
        {
            var attached = Settings.Current.tabStyle == "attached"; var on = Active; var asleepNow = Tab.State == TabState.Suspended && !Tab.Loading && !on;
            plate.CornerRadius = attached ? new CornerRadius(10, 10, 0, 0) : new CornerRadius(10); hover.CornerRadius = new CornerRadius(10);
            plate.Margin = attached ? new Thickness(0, 6, 0, 0) : new Thickness(0, 5, 0, 5); hover.Margin = new Thickness(0, 5, 0, 5);
            foreach (FrameworkElement e in new FrameworkElement[] { iconBox, title, close, sound }) { var m = e.Margin; e.Margin = new Thickness(m.Left, attached ? 3 : 0, m.Right, 0); }
            plate.Opacity = on ? 1 : 0; feet.Visibility = on && attached ? Visibility.Visible : Visibility.Collapsed; if (on && attached) Feet();
            hover.Animate(OpacityProperty, !on && IsMouseOver ? 1 : 0, 90);
            title.Text = Tab.DisplayTitle; title.Visibility = Tab.Pinned ? Visibility.Collapsed : Visibility.Visible; title.Opacity = asleepNow ? .6 : on ? 1 : .88;
            AutomationProperties.SetName(this, Tab.DisplayTitle); AutomationProperties.SetItemStatus(this, Tab.State.ToString());
            iconBox.Margin = new Thickness(Tab.Pinned ? 13 : 11, iconBox.Margin.Top, 8, 0);
            icon.Source = Tab.Icon; icon.Visibility = Tab.Icon != null && !Tab.Loading ? Visibility.Visible : Visibility.Hidden; icon.Opacity = asleepNow ? .5 : 1;
            fallback.Visibility = Tab.Icon == null && !Tab.Loading ? Visibility.Visible : Visibility.Hidden;
            fallback.SetIcon(Tab.State == TabState.Crashed ? "circle-alert" : Tab.Private && Tab.IsInternal ? "eye-off" : Internal(Tab.Url)); asleep.Visibility = asleepNow ? Visibility.Visible : Visibility.Collapsed;
            Spin(Tab.Loading);
            var sounding = Tab.Audible || Tab.Muted; soundIcon.SetIcon(Tab.Muted ? "volume-x" : "volume-2"); AutomationProperties.SetName(sound, Tab.Muted ? "Unmute tab" : "Mute tab");
            var showClose = !Tab.Pinned && (on || IsMouseOver) && (Width > 60 || on);
            close.Visibility = showClose ? Visibility.Visible : Visibility.Collapsed; sound.Visibility = sounding && !Tab.Pinned ? Visibility.Visible : Visibility.Collapsed;
            sound.Margin = new Thickness(0, sound.Margin.Top, showClose ? 28 : 7, 0); title.Margin = new Thickness(35, title.Margin.Top, (showClose ? 28 : 10) + (sounding ? 21 : 0), 0);
        }

        static string Internal(string url)
        {
            if (!url.StartsWith("starzline://")) return url == "" ? "star" : "globe";
            switch (new Uri(url).Host) { case "settings": return "settings"; case "history": return "history"; case "bookmarks": return "bookmark"; case "downloads": return "download"; case "memory": return "gauge"; case "extensions": return "puzzle"; default: return "star"; }
        }

        void Spin(bool on)
        {
            if (on == spinning) return; spinning = on; spinner.Visibility = on ? Visibility.Visible : Visibility.Collapsed; var r = (RotateTransform)spinner.RenderTransform;
            if (!on || !Ui.Motion) { r.BeginAnimation(RotateTransform.AngleProperty, null); return; }
            var a = new DoubleAnimation(0, 360, TimeSpan.FromMilliseconds(800)) { RepeatBehavior = RepeatBehavior.Forever }; Timeline.SetDesiredFrameRate(a, 30); r.BeginAnimation(RotateTransform.AngleProperty, a);
        }

        void Tip()
        {
            var state = Tab.State == TabState.Suspended ? (Tab.BytesWhenSuspended > 0 ? "Suspended. It was using " + Shell.Size(Tab.BytesWhenSuspended) + "." : "Not loaded yet, so it's using no memory.") : Tab.State == TabState.Frozen ? "Paused in the background" : Tab.State == TabState.Crashed ? "This page crashed" : "";
            var key = Tab.DisplayTitle + "\n" + Omnibox.HostOf(Tab.Url) + (state == "" ? "" : "\n" + state); if (key == tipFor) return; tipFor = key;
            var host = Tab.IsInternal ? "" : Omnibox.HostOf(Tab.Url); var p = new StackPanel { Children = { new TextBlock { Text = Tab.DisplayTitle, FontWeight = FontWeights.SemiBold } } };
            foreach (var line in new[] { host, state }) if (line != "") p.Children.Add(new TextBlock { Text = line, Margin = new Thickness(0, 2, 0, 0) }.Res(TextBlock.ForegroundProperty, "Text2"));
            ToolTip = new ToolTip { Content = p, Placement = System.Windows.Controls.Primitives.PlacementMode.Bottom, VerticalOffset = 2, Resources = { MergedDictionaries = { window.ThemeResources } } }; ToolTipService.SetInitialShowDelay(this, 500);
        }
        protected override System.Windows.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new TabPeer(this);

        /// <summary>Lets screen readers, and our own tests, see and switch tabs.</summary>
        sealed class TabPeer : System.Windows.Automation.Peers.FrameworkElementAutomationPeer, System.Windows.Automation.Provider.ISelectionItemProvider
        {
            readonly TabView v; public TabPeer(TabView v) : base(v) { this.v = v; }
            protected override System.Windows.Automation.Peers.AutomationControlType GetAutomationControlTypeCore() => System.Windows.Automation.Peers.AutomationControlType.TabItem;
            protected override string GetClassNameCore() => "StarzlineTab";
            public override object GetPattern(System.Windows.Automation.Peers.PatternInterface p) => p == System.Windows.Automation.Peers.PatternInterface.SelectionItem ? this : base.GetPattern(p);
            public bool IsSelected => v.Active; public System.Windows.Automation.Provider.IRawElementProviderSimple SelectionContainer => null;
            public void Select() => v.Dispatcher.BeginInvoke((Action)(() => v.window.Activate(v.Tab))); public void AddToSelection() => Select(); public void RemoveFromSelection() { }
        }
    }
}
