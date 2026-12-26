using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Shapes;

namespace Starzline.UI
{
    /// <summary>Orb, the assistant: a lit sphere with two eyes. He looks around while he's thinking, and holds still otherwise.</summary>
    sealed class OrbFace : Grid
    {
        readonly TranslateTransform look = new TranslateTransform(); readonly ScaleTransform blink = new ScaleTransform(1, 1); readonly double s; bool thinking;
        public OrbFace(double size)
        {
            s = size; Width = Height = size; IsHitTestVisible = false; HorizontalAlignment = HorizontalAlignment.Center; VerticalAlignment = VerticalAlignment.Center;
            Children.Add(new Ellipse().Res(Shape.FillProperty, "Accent"));
            // light from the upper left, shade at the lower right: enough to read as round at any size
            Children.Add(new Ellipse { Fill = Shade(Color.FromArgb(150, 255, 255, 255), Color.FromArgb(0, 255, 255, 255), new Point(.32, .24), .52) }); Children.Add(new Ellipse { Fill = Shade(Color.FromArgb(0, 20, 16, 40), Color.FromArgb(92, 20, 16, 40), new Point(.36, .3), .82) });
            var eyes = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center, RenderTransformOrigin = new Point(.5, .5), RenderTransform = new TransformGroup { Children = { blink, look } }, Margin = new Thickness(0, 0, 0, size * .06) };
            for (var i = 0; i < 2; i++) eyes.Children.Add(new Rectangle { Width = size * .135, Height = size * .3, RadiusX = size * .07, RadiusY = size * .07, Margin = new Thickness(size * .075, 0, size * .075, 0), Fill = new SolidColorBrush(Color.FromRgb(0x17, 0x1D, 0x33)) }); Children.Add(eyes);
        }
        static Brush Shade(Color a, Color b, Point at, double r) { var g = new RadialGradientBrush(a, b) { GradientOrigin = at, Center = at, RadiusX = r, RadiusY = r }; g.Freeze(); return g; }

        public void Think(bool on)
        {
            if (on == thinking) return; thinking = on; if (!on || !Ui.Motion) { look.BeginAnimation(TranslateTransform.XProperty, null); blink.BeginAnimation(ScaleTransform.ScaleYProperty, null); return; }
            var x = new DoubleAnimationUsingKeyFrames { RepeatBehavior = RepeatBehavior.Forever, Duration = TimeSpan.FromSeconds(2.4) }; foreach (var (t, v) in new[] { (0.0, 0.0), (.35, -.13), (.9, -.13), (1.2, .13), (1.8, .13), (2.15, 0.0) }) x.KeyFrames.Add(new EasingDoubleKeyFrame(v * s, TimeSpan.FromSeconds(t), new CubicEase { EasingMode = EasingMode.EaseInOut })); Timeline.SetDesiredFrameRate(x, 30); look.BeginAnimation(TranslateTransform.XProperty, x);
            var y = new DoubleAnimationUsingKeyFrames { RepeatBehavior = RepeatBehavior.Forever, Duration = TimeSpan.FromSeconds(2.4) }; foreach (var (t, v) in new[] { (0.0, 1.0), (1.0, 1.0), (1.07, .1), (1.16, 1.0) }) y.KeyFrames.Add(new LinearDoubleKeyFrame(v, TimeSpan.FromSeconds(t))); Timeline.SetDesiredFrameRate(y, 30); blink.BeginAnimation(ScaleTransform.ScaleYProperty, y);
        }
    }
}
