using System;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Shapes;
using Microsoft.Win32;
using Starzline.Core;

namespace Starzline.UI
{
    /// <summary>
    /// Colours. Surfaces are twilight blues rather than greys, and each accent is named after, and coloured like, a real star.
    /// The same values are handed to the web pages so both halves of the interface match.
    /// </summary>
    static class Theme
    {
        sealed class Palette { public string Frame, Surface, Field, Raised, Line, Text, Text2; }
        static readonly Palette Dark = new Palette { Frame = "#141A2B", Surface = "#20283F", Field = "#2C3552", Raised = "#273049", Line = "#38435F", Text = "#EDF0FA", Text2 = "#A6B0CE" };
        static readonly Palette Light = new Palette { Frame = "#D3DBEC", Surface = "#F8F9FD", Field = "#E8ECF6", Raised = "#FFFFFF", Line = "#D2D9E8", Text = "#1A2238", Text2 = "#56607C" };
        static readonly Palette Private = new Palette { Frame = "#1C152F", Surface = "#2A2144", Field = "#392E5A", Raised = "#332950", Line = "#4B3F70", Text = "#F2EDFF", Text2 = "#B9ACDC" };

        // dark accent, light accent, text on the light accent, accent used as text on light
        static readonly Dictionary<string, string[]> Accents = new Dictionary<string, string[]>
        {
            ["capella"] = new[] { "#F2C85B", "#E0A21B", "#1A2238", "#7A5600" },
            ["arcturus"] = new[] { "#F4A661", "#E07F2A", "#1A2238", "#944B08" },
            ["antares"] = new[] { "#F28B7B", "#D2503D", "#FFFFFF", "#A93A29" },
            ["spica"] = new[] { "#B9ABFF", "#6F58DB", "#FFFFFF", "#5A44C4" },
            ["rigel"] = new[] { "#8FB2FF", "#3565D6", "#FFFFFF", "#2A54B8" },
            ["vega"] = new[] { "#9CDCF2", "#1E7FA8", "#FFFFFF", "#166384" },
            ["sirius"] = new[] { "#E6EBF8", "#3A4668", "#FFFFFF", "#3A4668" },
        };

        public static bool IsDark { get; private set; } = true;
        public static event Action Changed;
        static ResourceDictionary current;

        static string[] A => Accents.TryGetValue(Settings.Current.accent, out var a) ? a : Accents["capella"];
        public static string AccentHex(bool p) => p ? "#C9B6FF" : IsDark ? A[0] : A[1];
        public static string OnAccentHex(bool p) => p || IsDark ? "#141A2B" : A[2];
        public static string AccentTextHex(bool p) => p ? "#C9B6FF" : IsDark ? A[0] : A[3];

        static bool SystemDark()
        {
            try { return (int)(Registry.GetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme", 1) ?? 1) == 0; } catch { return false; }
        }

        public static void Init()
        {
            Apply();
            Settings.Changed += k => { if (k == "theme" || k == "accent") Apply(); };
            SystemEvents.UserPreferenceChanged += (s, e) =>
            {
                if (e.Category == UserPreferenceCategory.General && Settings.Current.theme == "system" && SystemDark() != IsDark) Application.Current.Dispatcher.BeginInvoke((Action)Apply);
            };
        }

        static void Apply()
        {
            IsDark = Settings.Current.theme == "dark" || (Settings.Current.theme == "system" && SystemDark());
            var m = Application.Current.Resources.MergedDictionaries; var d = Build(false);
            if (current != null) m.Remove(current); m.Add(current = d); Changed?.Invoke();
        }

        public static ResourceDictionary Build(bool isPrivate)
        {
            var p = isPrivate ? Private : IsDark ? Dark : Light; var dark = isPrivate || IsDark; var d = new ResourceDictionary();
            void Put(string k, Color c) { var b = new SolidColorBrush(c); b.Freeze(); d[k] = b; }
            Put("Frame", Hex(p.Frame)); Put("Surface", Hex(p.Surface)); Put("Field", Hex(p.Field)); Put("Raised", Hex(p.Raised)); Put("Line", Hex(p.Line));
            Put("Text", Hex(p.Text)); Put("Text2", Hex(p.Text2)); Put("Accent", Hex(AccentHex(isPrivate))); Put("OnAccent", Hex(OnAccentHex(isPrivate))); Put("AccentText", Hex(AccentTextHex(isPrivate)));
            var ink = dark ? Colors.White : Hex("#1A2238");
            Put("Hover", Color.FromArgb((byte)(dark ? 22 : 18), ink.R, ink.G, ink.B)); Put("Press", Color.FromArgb((byte)(dark ? 38 : 32), ink.R, ink.G, ink.B));
            Put("Danger", Hex(dark ? "#FF9A8C" : "#B3261E"));
            return d;
        }

        public static Color Blend(Color a, Color b, double k) => Color.FromRgb((byte)(a.R + (b.R - a.R) * k), (byte)(a.G + (b.G - a.G) * k), (byte)(a.B + (b.B - a.B) * k));

        static readonly System.Runtime.CompilerServices.ConditionalWeakTable<System.Windows.Media.Imaging.BitmapSource, object> dominant = new System.Runtime.CompilerServices.ConditionalWeakTable<System.Windows.Media.Imaging.BitmapSource, object>();
        /// <summary>The main colour of a site's icon, or null when it's black, white or grey.</summary>
        public static Color? Dominant(System.Windows.Media.Imaging.BitmapSource icon)
        {
            if (icon == null) return null; if (dominant.TryGetValue(icon, out var hit)) return hit as Color?;
            var b = new System.Windows.Media.Imaging.FormatConvertedBitmap(icon, PixelFormats.Bgra32, null, 0); var px = new byte[b.PixelWidth * b.PixelHeight * 4]; b.CopyPixels(px, b.PixelWidth * 4, 0); var n = new double[12]; var sum = new double[12, 3]; double seen = 0;
            for (var i = 0; i < px.Length; i += 4)
            {
                if (px[i + 3] < 128) continue; seen++; double r = px[i + 2], g = px[i + 1], l = px[i], max = Math.Max(r, Math.Max(g, l)), min = Math.Min(r, Math.Min(g, l)), d = max - min; if (max < 45 || d / Math.Max(1, max) < .25) continue;
                var hue = max == r ? ((g - l) / d + 6) % 6 : max == g ? (l - r) / d + 2 : (r - g) / d + 4; var k = Math.Min(11, (int)(hue * 2)); var w = d / 255; n[k] += w; sum[k, 0] += r * w; sum[k, 1] += g * w; sum[k, 2] += l * w;
            }
            var best = 0; double all = 0; for (var k = 0; k < 12; k++) { all += n[k]; if (n[k] > n[best]) best = k; }
            object result = all < seen * .04 || n[best] == 0 ? new object() : (object)Color.FromRgb((byte)(sum[best, 0] / n[best]), (byte)(sum[best, 1] / n[best]), (byte)(sum[best, 2] / n[best])); dominant.Add(icon, result); return result as Color?;
        }

        public static Color Hex(string h) => (Color)ColorConverter.ConvertFromString(h);
        public static System.Drawing.Color PageBackground(bool isPrivate) => System.Drawing.ColorTranslator.FromHtml((isPrivate ? Private : IsDark ? Dark : Light).Surface);
        public static Color FrameColor(bool isPrivate) => Hex((isPrivate ? Private : IsDark ? Dark : Light).Frame);
    }

    /// <summary>Small helpers so views read as layout rather than plumbing.</summary>
    static class Ui
    {
        public static T Res<T>(this T e, DependencyProperty p, string key) where T : FrameworkElement { e.SetResourceReference(p, key); return e; }

        public static Path Icon(string name, double size = 16, string brush = null, double weight = 1.75)
        {
            var p = new Path { Data = Geo(name), Stretch = Stretch.None, StrokeThickness = weight * 24 / size * (size / 24) / (size / 24), StrokeLineJoin = PenLineJoin.Round, StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round, Width = 24, Height = 24, LayoutTransform = new ScaleTransform(size / 24, size / 24), IsHitTestVisible = false, VerticalAlignment = VerticalAlignment.Center, HorizontalAlignment = HorizontalAlignment.Center };
            p.StrokeThickness = weight * 24 / size * 0.86; // keeps the drawn line about the same thickness at every size
            if (brush != null) p.SetResourceReference(Shape.StrokeProperty, brush);
            else p.SetBinding(Shape.StrokeProperty, new System.Windows.Data.Binding("(TextElement.Foreground)") { RelativeSource = System.Windows.Data.RelativeSource.Self });
            return p;
        }

        static readonly Dictionary<string, Geometry> geos = new Dictionary<string, Geometry>();
        static Geometry Geo(string n) { if (geos.TryGetValue(n, out var g)) return g; g = Geometry.Parse(IconData.Paths[n]); g.Freeze(); return geos[n] = g; }
        public static void SetIcon(this Path p, string name) => p.Data = Geo(name);

        /// <summary>The Starzline mark: a four-point star.</summary>
        public static Path Star(double size, string brush = "Accent")
        {
            var g = Geometry.Parse("M12 1 C12.9 8 16 11.1 23 12 C16 12.9 12.9 16 12 23 C11.1 16 8 12.9 1 12 C8 11.1 11.1 8 12 1 Z"); g.Freeze();
            return new Path { Data = g, Width = size, Height = size, Stretch = Stretch.Uniform, IsHitTestVisible = false }.Res(Shape.FillProperty, brush);
        }

        public static bool Motion => SystemParameters.ClientAreaAnimation;
        public static void Animate(this UIElement e, DependencyProperty p, double to, int ms, Action done = null)
        {
            if (!Motion || ms == 0) { e.BeginAnimation(p, null); e.SetValue(p, to); done?.Invoke(); return; }
            var from = (double)e.GetValue(p); if (double.IsNaN(from)) from = to;
            var a = new DoubleAnimation(from, to, TimeSpan.FromMilliseconds(ms)) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut }, FillBehavior = FillBehavior.Stop };
            a.Completed += (s, x) => done?.Invoke(); e.SetValue(p, to); e.BeginAnimation(p, a);
        }
    }
}
