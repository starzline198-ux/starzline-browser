using System;
using System.Linq;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Documents;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Shapes;
using Starzline.Ai;
using Starzline.Core;

namespace Starzline.UI
{
    /// <summary>The Orb side panel. Drawn natively, so opening it starts no web process.</summary>
    sealed class AssistantPanel : DockPanel, IAgentView
    {
        readonly MainWindow window; readonly StackPanel log = new StackPanel { Margin = new Thickness(16, 4, 14, 12) }; readonly ScrollViewer scroll; readonly TextBox box; readonly Button send; readonly Path sendIcon; readonly Border setup; readonly DockPanel compose; readonly TextBlock context;
        readonly OrbFace face = new OrbFace(24); Agent agent; CancellationTokenSource running; TextBlock current; TaskCompletionSource<Approval> asking;

        public AssistantPanel(MainWindow w)
        {
            window = w; Width = 356; agent = new Agent(w, this);
            var head = new DockPanel { Height = 46, Margin = new Thickness(16, 0, 8, 0) }; SetDock(head, Dock.Top); void H(string icon, string name, Action a) { var b = new Button { Content = Ui.Icon(icon, 15), Width = 30, Height = 28, ToolTip = name }.Res(StyleProperty, "IconButton"); AutomationProperties.SetName(b, name); b.Click += (s, e) => a(); SetDock(b, Dock.Right); head.Children.Add(b); }
            H("x", "Close Orb", () => window.Run("assistant")); H("settings", "Assistant settings", () => window.OpenSettings("assistant")); H("pencil", "New chat", Reset); face.HorizontalAlignment = HorizontalAlignment.Left; head.Children.Add(face); head.Children.Add(new TextBlock { Text = "Orb", FontSize = 14, FontWeight = FontWeights.SemiBold, Margin = new Thickness(9, 0, 0, 0), VerticalAlignment = VerticalAlignment.Center });

            box = new TextBox { AcceptsReturn = true, TextWrapping = TextWrapping.Wrap, MaxHeight = 130, MinHeight = 24, Margin = new Thickness(12, 8, 4, 8), VerticalContentAlignment = VerticalAlignment.Center }.Res(StyleProperty, "BareInput"); AutomationProperties.SetName(box, "Message Orb");
            sendIcon = Ui.Icon("arrow-up", 16, "OnAccent"); send = new Button { Content = sendIcon, Width = 30, Height = 30, Margin = new Thickness(0, 0, 5, 5), VerticalAlignment = VerticalAlignment.Bottom }.Res(StyleProperty, "IconButton").Res(Control.BackgroundProperty, "Accent"); AutomationProperties.SetName(send, "Send"); send.Click += (s, e) => { if (running != null) running.Cancel(); else Send(box.Text); };
            box.PreviewKeyDown += (s, e) => { if (e.Key == Key.Enter && Keyboard.Modifiers == ModifierKeys.None) { e.Handled = true; if (running == null) Send(box.Text); } };
            var input = new DockPanel(); SetDock(send, Dock.Right); input.Children.Add(send); input.Children.Add(box); context = new TextBlock { FontSize = 11.5, Margin = new Thickness(4, 0, 4, 6), TextTrimming = TextTrimming.CharacterEllipsis }.Res(TextBlock.ForegroundProperty, "Text2");
            compose = new DockPanel { Margin = new Thickness(12, 4, 12, 12) }; SetDock(context, Dock.Top); compose.Children.Add(context); compose.Children.Add(new Border { CornerRadius = new CornerRadius(13), Child = input }.Res(Border.BackgroundProperty, "Field")); SetDock(compose, Dock.Bottom);
            scroll = new ScrollViewer { VerticalScrollBarVisibility = ScrollBarVisibility.Auto, Content = log }; setup = new Border { Padding = new Thickness(16, 10, 18, 16), Child = Setup() };
            Children.Add(head); Children.Add(compose); Children.Add(new Grid { Children = { scroll, setup } }); Refresh(); Settings.Changed += OnSetting; Reset();
        }
        void OnSetting(string k) { if (k.StartsWith("ai")) Refresh(); }
        public void Shut() { running?.Cancel(); asking?.TrySetResult(Approval.No); Settings.Changed -= OnSetting; AiClient.ReleaseLocalModel(); }
        public void Refresh() { var ok = AiClient.Ready; setup.Visibility = ok ? Visibility.Collapsed : Visibility.Visible; scroll.Visibility = compose.Visibility = ok ? Visibility.Visible : Visibility.Collapsed; TabChanged(); }
        public void TabChanged() { var t = window.ActiveTab; context.Text = t != null && Omnibox.IsWebUrl(t.Url) ? "Can see " + Omnibox.HostOf(t.Url) + " when you ask about it" : "Open a page to ask about it"; }
        public void FocusBox() { box.Focus(); Keyboard.Focus(box); }

        static TextBlock P(string s, string brush = "Text", double size = 13) => new TextBlock { Text = s, TextWrapping = TextWrapping.Wrap, FontSize = size, LineHeight = size * 1.55 }.Res(TextBlock.ForegroundProperty, brush);

        UIElement Setup()
        {
            var connect = new Button { Content = "Connect for free", HorizontalAlignment = HorizontalAlignment.Left, Margin = new Thickness(0, 16, 0, 8), Height = 34 }.Res(StyleProperty, "PrimaryButton"); connect.Click += async (s, e) => { try { await AiClient.ConnectAsync(u => window.OpenTab(u, true)); Refresh(); FocusBox(); } catch (OperationCanceledException) { } catch (Exception ex) { window.Toast(ex is AiException ? ex.Message : "Couldn't connect. Try again."); } };
            var other = new Button { Content = "Use another provider", HorizontalAlignment = HorizontalAlignment.Left }.Res(StyleProperty, "TextButton"); other.Click += (s, e) => window.OpenSettings("assistant"); var h = P("Ask about a page, or have things done for you", "Text", 17); h.FontWeight = FontWeights.SemiBold;
            var a = P("Orb can summarise what you're reading, click and type for you, and turn what's on a page into a file. It checks with you before it changes anything.", "Text2"); a.Margin = new Thickness(0, 8, 0, 0); var b = P("Free models come from OpenRouter, which needs a free account. You get about 50 requests a day. What you ask, and the text of pages you ask about, is sent to the company running the model, so don't use it with private pages.", "Text2", 12); b.Margin = new Thickness(0, 14, 0, 0); var big = new OrbFace(76) { HorizontalAlignment = HorizontalAlignment.Left, Margin = new Thickness(0, 14, 0, 22) }; return new StackPanel { Children = { big, h, a, connect, other, b } };
        }

        void Reset()
        {
            running?.Cancel(); agent = new Agent(window, this); log.Children.Clear(); log.Children.Add(new OrbFace(52) { HorizontalAlignment = HorizontalAlignment.Left, Margin = new Thickness(0, 18, 0, 14) }); var hi = P("What can I do for you?", "Text", 17); hi.FontWeight = FontWeights.SemiBold; log.Children.Add(hi);
            foreach (var idea in new[] { "Summarise this page", "Put the items on this page in a spreadsheet", "Free up memory" }) { var i = idea; var b = new Button { Content = idea, HorizontalAlignment = HorizontalAlignment.Left, Margin = new Thickness(0, 8, 0, 0) }.Res(StyleProperty, "TextButton"); b.Click += (s, e) => Send(i); log.Children.Add(b); } if (IsLoaded) FocusBox();
        }

        public async void Send(string text)
        {
            text = (text ?? "").Trim(); if (text == "" || running != null || !AiClient.Ready) return; box.Text = ""; if (log.Children.OfType<Button>().Any()) log.Children.Clear();
            log.Children.Add(new Border { CornerRadius = new CornerRadius(13, 13, 4, 13), Padding = new Thickness(12, 8, 12, 8), Margin = new Thickness(36, 14, 0, 4), HorizontalAlignment = HorizontalAlignment.Right, Child = P(text) }.Res(Border.BackgroundProperty, "Field")); current = null; var stop = running = new CancellationTokenSource(); face.Think(true); sendIcon.SetIcon("square"); AutomationProperties.SetName(send, "Stop"); Bottom();
            var wait = P("Thinking…", "Text2"); wait.Margin = new Thickness(0, 8, 0, 0); log.Children.Add(wait); waiting = wait; var mine = agent;
            try { await agent.RunAsync(text, stop.Token); if (mine == agent && current == null && waiting != null) Text("Done."); }
            catch (OperationCanceledException) { if (mine == agent) Line("Stopped.", "Text2"); }
            catch (AiException ex) { if (mine == agent) Line(ex.Message, "Danger"); }
            catch (Exception ex) { Log.Error("Assistant", ex); if (mine == agent) Line("Something went wrong. Try again.", "Danger"); }
            finally { if (waiting == wait) Unwait(); if (running == stop) { running = null; face.Think(false); sendIcon.SetIcon("arrow-up"); AutomationProperties.SetName(send, "Send"); } Bottom(); }
        }
        TextBlock waiting; void Unwait() { if (waiting != null) log.Children.Remove(waiting); waiting = null; }
        void Line(string s, string brush) { Unwait(); var p = P(s, brush); p.Margin = new Thickness(0, 8, 0, 0); log.Children.Add(p); Bottom(); }
        void Bottom() => Dispatcher.BeginInvoke((Action)scroll.ScrollToEnd, System.Windows.Threading.DispatcherPriority.Background);

        public void Text(string soFar)
        {
            if (current == null) { Unwait(); current = P(""); current.Margin = new Thickness(0, 8, 0, 0); var c = current; c.ContextMenu = Menus.Make(window, Menus.Item("Copy", "copy", () => { try { Clipboard.SetText(new TextRange(c.ContentStart, c.ContentEnd).Text); } catch { } })); log.Children.Add(current); }
            Format(current, soFar); Bottom();
        }
        public void Step(string icon, string text)
        {
            Unwait(); current = null; var i = Ui.Icon(icon, 14, "AccentText"); i.VerticalAlignment = VerticalAlignment.Top; i.Margin = new Thickness(0, 2, 0, 0); var d = new DockPanel { Margin = new Thickness(0, 8, 0, 0), Children = { i } }; var t = P(text, "Text2", 12.5); t.Margin = new Thickness(9, 0, 0, 0); d.Children.Add(t); log.Children.Add(d); Bottom();
        }
        /// <summary>A finished file, ready to download. Nothing is written to disk until the person asks for it.</summary>
        public void File(MadeFile f)
        {
            Unwait(); current = null; var g = new DockPanel(); var b = new Button { Content = "Download" }.Res(StyleProperty, "PrimaryButton"); AutomationProperties.SetName(b, "Download " + f.Name); SetDock(b, Dock.Right); g.Children.Add(b); g.Children.Add(Ui.Icon("file", 20, "AccentText")); g.Children.Add(new StackPanel { Margin = new Thickness(11, 0, 8, 0), VerticalAlignment = VerticalAlignment.Center, Children = { new TextBlock { Text = f.Name, TextTrimming = TextTrimming.CharacterEllipsis, ToolTip = f.Name }, P(f.About, "Text2", 12) } }); string saved = null;
            b.Click += (s, e) => { if (saved != null) { Shell.ShowInFolder(saved); return; } try { saved = Downloads.SaveMade(f.Name, f.Bytes); b.Content = "Show in folder"; } catch (Exception ex) { Log.Error("Saving file", ex); window.Toast("Couldn't save the file: " + ex.Message); } };
            log.Children.Add(new Border { CornerRadius = new CornerRadius(12), Padding = new Thickness(13, 10, 10, 10), Margin = new Thickness(0, 10, 0, 2), Child = g }.Res(Border.BackgroundProperty, "Field")); Bottom();
        }
        public Task<Approval> AskAsync(string question, bool offerSite)
        {
            Unwait(); current = null; var task = asking = new TaskCompletionSource<Approval>(); var card = new Border { CornerRadius = new CornerRadius(12), Padding = new Thickness(13, 11, 13, 12), Margin = new Thickness(0, 10, 0, 2), BorderThickness = new Thickness(1.5) }.Res(Border.BorderBrushProperty, "Accent"); var row = new WrapPanel { Margin = new Thickness(0, 10, 0, 0) };
            void B(string label, Approval r, bool primary) { var b = new Button { Content = label, Margin = new Thickness(0, 0, 7, 4) }.Res(StyleProperty, primary ? "PrimaryButton" : "TextButton"); b.Click += (s, e) => task.TrySetResult(r); row.Children.Add(b); }
            B("Allow", Approval.Once, true); if (offerSite) B("Allow on this site", Approval.Site, false); B("Don't", Approval.No, false); card.Child = new StackPanel { Children = { P(question), row } }; log.Children.Add(card); Bottom();
            var reg = running?.Token.Register(() => task.TrySetCanceled()); return Finish(); async Task<Approval> Finish() { try { return await task.Task; } finally { reg?.Dispose(); log.Children.Remove(card); } }
        }

        // just enough formatting for chat: bold, code, links, headings and lists
        void Format(TextBlock t, string md)
        {
            t.Inlines.Clear(); var first = true;
            foreach (var raw in md.Trim().Split('\n'))
            {
                if (!first) t.Inlines.Add(new LineBreak()); first = false; var line = raw.TrimEnd(); var bold = false; var h = Regex.Match(line, @"^#{1,6}\s+(.*)"); if (h.Success) { line = h.Groups[1].Value; bold = true; } line = Regex.Replace(line, @"^(\s*)[-*]\s+", "$1•  "); var at = 0;
                foreach (Match m in Regex.Matches(line, @"\*\*(.+?)\*\*|`([^`]+)`|\[([^\]]+)\]\((https?://[^)\s]+)\)"))
                {
                    Plain(line.Substring(at, m.Index - at)); at = m.Index + m.Length; if (m.Groups[1].Success) t.Inlines.Add(new Bold(new Run(m.Groups[1].Value))); else if (m.Groups[2].Success) t.Inlines.Add(new Run(m.Groups[2].Value) { FontFamily = new FontFamily("Cascadia Mono, Consolas") });
                    else { var url = m.Groups[4].Value; var a = new Hyperlink(new Run(m.Groups[3].Value)) { ToolTip = url }; a.SetResourceReference(TextElement.ForegroundProperty, "AccentText"); a.Click += (s, e) => window.OpenTab(url, true); t.Inlines.Add(a); }
                }
                Plain(line.Substring(at)); void Plain(string s) { if (s != "") t.Inlines.Add(bold ? (Inline)new Bold(new Run(s)) : new Run(s)); }
            }
        }
    }

    sealed partial class MainWindow
    {
        AssistantPanel assistant;
        public void OpenSettings(string section)
        {
            var url = "starzline://settings/#" + section; var open = Tabs.FirstOrDefault(t => t.Url.StartsWith("starzline://settings")); if (open != null) { Activate(open); open.Navigate(url); } else OpenTab(url, true);
        }
        void ToggleAssistant()
        {
            if (Private) { Toast("Orb is off in private windows, because it sends page text to an AI company."); return; } if (assistant != null) { CloseAssistant(); FocusPage(); return; }
            assistant = new AssistantPanel(this); side.Child = assistant; side.Width = assistant.Width; root.UpdateLayout(); PlaceAll(); assistant.FocusBox();
        }
        void CloseAssistant() { if (assistant == null) return; assistant.Shut(); assistant = null; side.Child = null; side.Width = 0; root.UpdateLayout(); PlaceAll(); }
        void AssistantTabChanged() => assistant?.TabChanged();
        public void AskAssistant(string text) { if (assistant == null) ToggleAssistant(); assistant?.Send("Explain this: " + text); }
    }
}
