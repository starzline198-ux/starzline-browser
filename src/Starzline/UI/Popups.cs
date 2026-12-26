using System;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Effects;
using System.Windows.Threading;

namespace Starzline.UI
{
    /// <summary>A rounded panel that floats over the page and closes when you click elsewhere.</summary>
    sealed class FloatingPanel : Popup
    {
        public readonly Border Card;
        public FloatingPanel(MainWindow w, double width, bool stays = false)
        {
            AllowsTransparency = true; StaysOpen = stays; Placement = PlacementMode.Bottom; Resources.MergedDictionaries.Add(w.ThemeResources);
            Card = new Border { Width = width, Margin = new Thickness(12, 4, 12, 16), CornerRadius = new CornerRadius(14), BorderThickness = new Thickness(1), Padding = new Thickness(8), Effect = new DropShadowEffect { BlurRadius = 18, ShadowDepth = 3, Direction = 270, Opacity = .3 } }
                .Res(Border.BackgroundProperty, "Raised").Res(Border.BorderBrushProperty, "Line");
            TextOptions.SetTextFormattingMode(Card, TextFormattingMode.Ideal);
            Child = Card;
            Card.SetResourceReference(TextBlock.FontFamilyProperty, "UiFont"); Card.SetResourceReference(TextBlock.ForegroundProperty, "Text"); TextBlock.SetFontSize(Card, 13);
            Opened += (s, e) => { Card.Opacity = 0; Card.Animate(UIElement.OpacityProperty, 1, 110); };
            KeyDown += (s, e) => { if (e.Key == Key.Escape) { IsOpen = false; e.Handled = true; } };
        }
        /// <summary>Lines the card's right edge up with the target's right edge.</summary>
        public void OpenRightOf(FrameworkElement target)
        {
            PlacementTarget = target; Placement = PlacementMode.Custom;
            CustomPopupPlacementCallback = (pop, tgt, off) => new[] { new CustomPopupPlacement(new Point(tgt.Width - pop.Width + 12, tgt.Height), PopupPrimaryAxis.Horizontal) };
            IsOpen = true;
        }
        public void OpenBelow(FrameworkElement target, double dx = -12) { PlacementTarget = target; HorizontalOffset = dx; IsOpen = true; }
    }

    static class Menus
    {
        public static MenuItem Item(string text, string icon, Action run, string keys = null, bool enabled = true)
        {
            var m = new MenuItem { Header = new TextBlock { Text = text, TextTrimming = TextTrimming.CharacterEllipsis, MaxWidth = 320 }, Icon = icon == null ? null : Ui.Icon(icon, 15, "Text2"), InputGestureText = Pretty(keys), IsEnabled = enabled };
            System.Windows.Automation.AutomationProperties.SetName(m, text);
            if (run != null) m.Click += (s, e) => { if (e.Source == m) m.Dispatcher.BeginInvoke(run); }; return m;
        }
        public static string Pretty(string k) => (k ?? "").Replace("Escape", "Esc").Replace("PageDown", "PgDn").Replace("PageUp", "PgUp").Replace("Delete", "Del");
        public static ContextMenu Make(MainWindow w, params object[] items)
        {
            var c = new ContextMenu(); c.Resources.MergedDictionaries.Add(w.ThemeResources);
            foreach (var i in items) if (i != null) c.Items.Add(i is string ? new Separator() : i);
            return c;
        }
        public static void Under(ContextMenu m, FrameworkElement target)
        {
            m.PlacementTarget = target; m.Placement = PlacementMode.Custom;
            m.CustomPopupPlacementCallback = (pop, tgt, off) => new[] { new CustomPopupPlacement(new Point(tgt.Width - pop.Width + 10, tgt.Height + 2), PopupPrimaryAxis.Horizontal) }; m.IsOpen = true;
        }
    }

    /// <summary>A small question box in the browser's own style.</summary>
    sealed class Dialog : Window
    {
        string result;
        Dialog(MainWindow owner, string title, string text, (string label, bool primary)[] buttons)
        {
            Owner = owner; Resources.MergedDictionaries.Add(owner.ThemeResources); WindowStyle = WindowStyle.None; AllowsTransparency = true; Background = Brushes.Transparent; ShowInTaskbar = false; ResizeMode = ResizeMode.NoResize; Title = title;
            SizeToContent = SizeToContent.WidthAndHeight; WindowStartupLocation = WindowStartupLocation.CenterOwner; SetResourceReference(FontFamilyProperty, "UiFont");
            var row = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Margin = new Thickness(0, 20, 0, 0) };
            foreach (var (label, primary) in buttons)
            {
                var b = new Button { Content = label, Margin = new Thickness(8, 0, 0, 0), IsDefault = primary }; b.SetResourceReference(StyleProperty, primary ? "PrimaryButton" : "TextButton");
                b.Click += (s, e) => { result = label; Close(); }; row.Children.Add(b);
            }
            var body = new StackPanel { Children = { new TextBlock { Text = title, FontSize = 16, FontWeight = FontWeights.SemiBold }.Res(TextBlock.ForegroundProperty, "Text"), new TextBlock { Text = text, FontSize = 13, TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 8, 0, 0), LineHeight = 20 }.Res(TextBlock.ForegroundProperty, "Text2"), row } };
            Content = new Border { Width = 400, Margin = new Thickness(20), Padding = new Thickness(22, 20, 22, 20), CornerRadius = new CornerRadius(16), BorderThickness = new Thickness(1), Child = body, Effect = new DropShadowEffect { BlurRadius = 20, ShadowDepth = 4, Direction = 270, Opacity = .35 } }.Res(Border.BackgroundProperty, "Raised").Res(Border.BorderBrushProperty, "Line");
            KeyDown += (s, e) => { if (e.Key == Key.Escape) Close(); };
        }
        public static string Show(MainWindow owner, string title, string text, params (string, bool)[] buttons) { var d = new Dialog(owner, title, text, buttons); d.ShowDialog(); return d.result; }
    }
}
