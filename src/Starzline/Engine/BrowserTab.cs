using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using Microsoft.Web.WebView2.Core;
using Newtonsoft.Json.Linq;
using Starzline.Core;
using Starzline.UI;

namespace Starzline.Engine
{
    enum TabState
    {
        /// <summary>Has a running page.</summary>
        Live,
        /// <summary>The page is still in memory but its scripts are paused and its memory may be trimmed. Instant to return to.</summary>
        Frozen,
        /// <summary>The page's process has been released. The address, back/forward list and scroll position are kept.</summary>
        Suspended,
        Crashed,
    }

    /// <summary>A question or notice shown under the toolbar for one tab.</summary>
    sealed class Prompt
    {
        public string Icon, Text;
        public bool Stays; // about the browser, not the page, so opening another page doesn't dismiss it
        public List<(string label, Action run, bool primary)> Buttons = new List<(string, Action, bool)>();
        public Action Dismissed;
    }

    sealed class BrowserTab
    {
        static int nextId = 1;
        public readonly int Id = nextId++;
        public MainWindow Window;
        public readonly bool Private;

        public string Url = "";
        public string Title = "";
        public BitmapSource Icon;
        public bool Pinned, Loading, Audible, Muted, OpenedByPage;
        public TabState State = TabState.Suspended;
        public DateTime LastActive = DateTime.UtcNow;
        /// <summary>Private working set of this tab's own processes, measured right before it was suspended. 0 if not measured.</summary>
        public long BytesWhenSuspended;
        public int ActiveDownloads;
        public bool UsingDevices;            // camera or microphone allowed on this page
        public string CertErrorHost;
        public readonly List<Prompt> Prompts = new List<Prompt>();

        CoreWebView2Controller controller;
        Task<CoreWebView2> creating;
        public CoreWebView2 Core { get; private set; }
        public CoreWebView2Controller Controller => controller;

        // Back/forward entries from before a suspension. The engine can't load these into a new view, so we step through them ourselves.
        List<NavEntry> back = new List<NavEntry>(), forward = new List<NavEntry>(), live = new List<NavEntry>();
        int liveIndex; bool resetAfterCommit; double restoreScroll; bool frozenDirty; double lastScroll;
        string guessedHttps; bool internalAllowed, typedNavigation, closed;

        public event Action<BrowserTab> Changed;
        void Notify() => Changed?.Invoke(this);

        public BrowserTab(MainWindow w, bool isPrivate) { Window = w; Private = isPrivate; }

        public bool IsActive => Window != null && Window.ActiveTab == this;
        public bool IsInternal => Url.StartsWith("starzline://");
        public string DisplayTitle => !string.IsNullOrWhiteSpace(Title) ? Title : Url == "" || Url == "about:blank" ? "New tab" : Omnibox.Display(Url);

        // ---------- creating and showing the page ----------

        public Task<CoreWebView2> EnsureAsync(bool navigate = true)
        {
            if (Core != null) return Task.FromResult(Core);
            return creating ?? (creating = CreateAsync(navigate));
        }

        async Task<CoreWebView2> CreateAsync(bool navigate)
        {
            try
            {
                var c = await BrowserEngine.CreateControllerAsync(Window.Handle, Private, Theme.PageBackground(Private));
                if (closed) { c.Close(); return null; }
                controller = c; Core = c.CoreWebView2; State = TabState.Live;
                Attach();
                controller.IsVisible = false;
                Window.PlaceWebView(this);
                if (IsActive) Show();
                if (navigate && Url != "") { await Task.WhenAny(watching, Task.Delay(1500)); if (closed || Core == null) return null; internalAllowed = true; Core.Navigate(Url); } // the typing watch has to be in place before the first page is
                Notify(); return Core;
            }
            finally { creating = null; }
        }

        void Attach()
        {
            var s = Core.Settings;
            s.AreHostObjectsAllowed = false;
            s.IsWebMessageEnabled = false; // switched on only for our own pages, in OnNavigationStarting
            s.IsStatusBarEnabled = true; s.IsZoomControlEnabled = true; s.IsPinchZoomEnabled = true; s.IsSwipeNavigationEnabled = true;
            s.IsReputationCheckingRequired = true; // SmartScreen: phishing and malware warnings
            Core.IsMuted = Muted;
            Core.AddWebResourceRequestedFilter("starzline://*", CoreWebView2WebResourceContext.All);
            Core.WebResourceRequested += (o, e) => InternalPages.Serve(this, e);
            Core.WebMessageReceived += (o, e) => { if (e.Source.StartsWith("starzline://")) Bridge.Handle(this, e.Source, e.WebMessageAsJson); };
            Core.NavigationStarting += OnNavigationStarting;
            Core.FrameNavigationStarting += (o, e) => { if (e.Uri.StartsWith("starzline:", StringComparison.OrdinalIgnoreCase)) e.Cancel = true; };
            Core.ContentLoading += OnContentLoading;
            Core.NavigationCompleted += OnNavigationCompleted;
            Core.SourceChanged += (o, e) =>
            {
                Url = Core.Source; if (IsInternal) Icon = null;
                if (!e.IsNewDocument && !Private) History.Add(Url, Core.DocumentTitle, false);
                Notify(); Session.Changed();
            };
            Core.HistoryChanged += async (o, e) => { await ReadNavAsync(); Notify(); };
            Core.DocumentTitleChanged += (o, e) => { Title = Core.DocumentTitle; if (!Private) History.SetTitle(Core.Source, Title); Notify(); Session.Changed(); };
            Core.FaviconChanged += OnFavicon;
            Core.IsDocumentPlayingAudioChanged += (o, e) => { Audible = Core.IsDocumentPlayingAudio; Notify(); };
            Core.IsMutedChanged += (o, e) => { Muted = Core.IsMuted; Notify(); };
            Core.NewWindowRequested += OnNewWindow;
            Core.WindowCloseRequested += (o, e) => Later(() => Window.CloseTab(this));
            Core.ContainsFullScreenElementChanged += (o, e) => { if (IsActive) Window.SetPageFullscreen(Core.ContainsFullScreenElement); };
            Core.DownloadStarting += OnDownload;
            Core.PermissionRequested += OnPermission;
            Core.ServerCertificateErrorDetected += (o, e) => { CertErrorHost = Omnibox.HostOf(e.RequestUri); Later(Notify); }; // default action: the engine's own warning page
            Core.ProcessFailed += OnProcessFailed;
            Core.ContextMenuRequested += (o, e) => PageMenu.Customise(this, e);
            Core.LaunchingExternalUriScheme += (o, e) => { }; // keep the engine's "open this app?" question
            controller.AcceleratorKeyPressed += (o, e) =>
            {
                if (e.KeyEventKind != CoreWebView2KeyEventKind.KeyDown && e.KeyEventKind != CoreWebView2KeyEventKind.SystemKeyDown) return;
                if (Commands.Match(System.Windows.Input.KeyInterop.KeyFromVirtualKey((int)e.VirtualKey)) is string cmd && !(cmd == "stop" && !Loading))
                {
                    e.Handled = true; Later(() => Window.Run(cmd));
                }
            };
            controller.GotFocus += (o, e) => Window.WebGotFocus();
            controller.MoveFocusRequested += (o, e) => { e.Handled = true; Later(() => Window.FocusChrome(e.Reason == CoreWebView2MoveFocusReason.Previous)); };
            Core.FrameCreated += (o, e) => KeepFrame(e.Frame); watching = TrackTyping();
        }

        static void Later(Action a) => Dispatcher.CurrentDispatcher.BeginInvoke(a);

        public void Show()
        {
            LastActive = DateTime.UtcNow;
            if (controller == null) return;
            try
            {
                if (State == TabState.Frozen) { Core.Resume(); State = TabState.Live; }
                Core.MemoryUsageTargetLevel = CoreWebView2MemoryUsageTargetLevel.Normal;
                controller.IsVisible = true;
            }
            catch (Exception ex) when (IsGone(ex)) { BrowserEngine.MarkLost(); return; }
            Notify();
        }

        public void Hide()
        {
            LastActive = DateTime.UtcNow;
            if (controller != null) try { controller.IsVisible = false; } catch (Exception ex) when (IsGone(ex)) { BrowserEngine.MarkLost(); }
        }

        public void Focus() { try { controller?.MoveFocus(CoreWebView2MoveFocusReason.Programmatic); } catch (Exception ex) when (IsGone(ex) || ex is ArgumentException) { } }

        static bool IsGone(Exception ex) => ex is InvalidOperationException || ex is COMException || ex is ObjectDisposedException;

        // ---------- navigation ----------

        public void Navigate(OmniResult r, bool typed = false)
        {
            guessedHttps = r.GuessedScheme ? r.Url : null; typedNavigation = typed;
            Navigate(r.Url);
        }

        public async void Navigate(string url)
        {
            var fresh = Core == null;
            if (State == TabState.Suspended || State == TabState.Crashed) { restoreScroll = 0; if (Url != "" && Url != url) { back = back.Concat(new[] { new NavEntry { url = Url, title = Title } }).ToList(); forward.Clear(); } }
            if (fresh) { Url = url; Title = ""; Icon = null; }
            State = TabState.Live; Loading = true; Notify();
            try
            {
                var c = await EnsureAsync(false); if (c == null) return;
                if (State == TabState.Frozen) Show();
                internalAllowed = true; c.Navigate(url);
            }
            catch (ArgumentException) { Loading = false; Notify(); }
            catch (Exception ex) { Loading = false; Notify(); Window.EngineFailed(ex); }
        }

        void OnNavigationStarting(object o, CoreWebView2NavigationStartingEventArgs e)
        {
            var toInternal = e.Uri.StartsWith("starzline:", StringComparison.OrdinalIgnoreCase);
            // websites can't send you to browser pages; only the browser itself, or one of its own pages, can
            if (toInternal && !internalAllowed && !Core.Source.StartsWith("starzline://")) { e.Cancel = true; return; }
            internalAllowed = false;
            Core.Settings.IsWebMessageEnabled = toInternal;
            if (!e.IsRedirected) { UsingDevices = false; if (Omnibox.HostOf(e.Uri) != CertErrorHost) CertErrorHost = null; }
            foreach (var p in Prompts.Where(p => !p.Stays).ToList()) Dismiss(p);
            Loading = true; Notify();
        }

        async void OnContentLoading(object o, CoreWebView2ContentLoadingEventArgs e)
        {
            // pages that set no background expect white
            controller.DefaultBackgroundColor = IsInternal ? Theme.PageBackground(Private) : System.Drawing.Color.White;
            if (!e.IsErrorPage && !Private) History.Add(Core.Source, Core.DocumentTitle, typedNavigation);
            typedNavigation = false;
            if (resetAfterCommit)
            {
                resetAfterCommit = false;
                try { await Core.CallDevToolsProtocolMethodAsync("Page.resetNavigationHistory", "{}"); await ReadNavAsync(); Notify(); } catch (Exception ex) when (IsGone(ex)) { }
            }
        }

        async void OnNavigationCompleted(object o, CoreWebView2NavigationCompletedEventArgs e)
        {
            Loading = false;
            var g = guessedHttps; guessedHttps = null;
            if (!e.IsSuccess && g != null && g.StartsWith("https://") && (e.WebErrorStatus == CoreWebView2WebErrorStatus.CannotConnect || e.WebErrorStatus == CoreWebView2WebErrorStatus.ConnectionAborted
                || e.WebErrorStatus == CoreWebView2WebErrorStatus.ConnectionReset || e.WebErrorStatus == CoreWebView2WebErrorStatus.Timeout || e.WebErrorStatus == CoreWebView2WebErrorStatus.ServerUnreachable))
            {
                Core.Navigate("http://" + g.Substring(8)); return; // typed without a scheme, and the site has no https
            }
            if (e.IsSuccess && restoreScroll > 0)
            {
                var y = restoreScroll; restoreScroll = 0;
                try { await Core.ExecuteScriptAsync("scrollTo({top:" + y.ToString("0", System.Globalization.CultureInfo.InvariantCulture) + ",behavior:'instant'})"); } catch (Exception ex) when (IsGone(ex)) { }
            }
            Notify(); Session.Changed();
        }

        public void Reload(bool hard = false)
        {
            if (Core == null) { if (State == TabState.Crashed) State = TabState.Suspended; Window.Activate(this); return; }
            if (hard) Core.CallDevToolsProtocolMethodAsync("Page.reload", "{\"ignoreCache\":true}"); else Core.Reload();
        }
        public void Stop() => Core?.Stop();

        public bool CanGoBack => (Core?.CanGoBack ?? false) || back.Count > 0;
        public bool CanGoForward => (Core?.CanGoForward ?? false) || forward.Count > 0;
        public void GoBack() { if (Core?.CanGoBack == true) Core.GoBack(); else if (back.Count > 0) StepRestored(-1); }
        public void GoForward() { if (Core?.CanGoForward == true) Core.GoForward(); else if (forward.Count > 0) StepRestored(1); }

        void StepRestored(int by)
        {
            var (all, i) = FullNav(); var t = i + by; if (t < 0 || t >= all.Count) return;
            back = all.Take(t).ToList(); forward = all.Skip(t + 1).ToList(); live = new List<NavEntry> { all[t] }; liveIndex = 0;
            if (Core == null) { Url = all[t].url; Title = all[t].title; Window.Activate(this); return; }
            resetAfterCommit = true; internalAllowed = true; Core.Navigate(all[t].url);
        }

        (List<NavEntry>, int) FullNav()
        {
            var mid = live.Count > 0 ? live : new List<NavEntry> { new NavEntry { url = Url, title = Title } };
            var idx = live.Count > 0 ? liveIndex : 0;
            return (back.Concat(mid).Concat(forward).ToList(), back.Count + idx);
        }

        async Task ReadNavAsync()
        {
            if (Core == null || resetAfterCommit) return;
            try
            {
                var j = JObject.Parse(await Core.CallDevToolsProtocolMethodAsync("Page.getNavigationHistory", "{}"));
                var list = j["entries"].Select(x => new NavEntry { url = (string)x["url"], title = (string)x["title"] }).ToList();
                if (resetAfterCommit || list.Count == 0) return;
                var i = (int)j["currentIndex"];
                if (list.Count > 1 && (i > 0 || live.Count > 1)) forward.Clear(); // went somewhere new after coming back, so the old forward list no longer applies
                live = list; liveIndex = i;
            }
            catch (Exception ex) when (IsGone(ex) || ex is NullReferenceException) { }
        }

        // ---------- saving memory ----------

        /// <summary>Why this tab must be left running, or null if it can be put to sleep.</summary>
        public string BusyReason(bool manual = false)
        {
            if (Core == null) return "Already suspended";
            if (IsActive) return "You're looking at it";
            if (Audible && !Muted) return "Playing sound";
            if (ActiveDownloads > 0) return "Downloading";
            if (UsingDevices) return "Using your camera or microphone";
            if (creating != null || Loading) return "Still loading";
            if (Prompts.Count > 0) return "Waiting for your answer";
            if (manual) return null;
            if (Pinned && !Settings.Current.suspendPinned && Settings.Current.memoryMode != "maximum") return "Pinned";
            var h = Omnibox.HostOf(Url);
            if (Settings.Current.neverSuspend.Any(x => h == x || h.EndsWith("." + x))) return "On your keep-awake list";
            return null;
        }

        // Runs apart from the page's own scripts, so sites can't see or change it. It only remembers whether something was typed and not submitted.
        const string World = "starzline";
        Task watching = Task.CompletedTask; readonly List<CoreWebView2Frame> frames = new List<CoreWebView2Frame>();
        void KeepFrame(CoreWebView2Frame f) { frames.Add(f); f.Destroyed += (o, e) => frames.Remove(f); f.FrameCreated += (o, e) => KeepFrame(e.Frame); }
        // Embedded pages (comment boxes, forms) can live in another process, so ask each one whether a field differs from how it was served.
        const string FrameTyping = "[...document.querySelectorAll('textarea,input,[contenteditable=true]')].some(e=>e.isContentEditable?e.textContent.trim()!=='':(e.tagName==='TEXTAREA'||/^(text|search|email|url|tel|number|password)$/.test(e.type))&&e.value!==e.defaultValue)";
        async Task<bool> FramesTypedAsync()
        {
            foreach (var f in frames.ToList()) try { if (f.IsDestroyed() == 0 && await Within(f.ExecuteScriptAsync(FrameTyping), 1500) == "true") return true; } catch (Exception ex) when (ex is InvalidOperationException || ex is System.Runtime.InteropServices.COMException) { frames.Remove(f); }
            return false;
        }
        async Task TrackTyping()
        {
            try
            {
                await Core.CallDevToolsProtocolMethodAsync("Page.enable", "{}");
                var js = "(()=>{let d=false;addEventListener('input',e=>{if(e.isTrusted&&e.target&&e.target.type!=='range')d=true},true);addEventListener('submit',()=>{d=false},true);globalThis.__szDirty=()=>d})()";
                await Core.CallDevToolsProtocolMethodAsync("Page.addScriptToEvaluateOnNewDocument", new JObject { ["source"] = js, ["worldName"] = World }.ToString());
            }
            catch (Exception ex) when (IsGone(ex) || ex is NullReferenceException) { }
        }

        static async Task<T> Within<T>(Task<T> t, int ms) => await Task.WhenAny(t, Task.Delay(ms)) == t ? await t : throw new TimeoutException();

        /// <summary>Runs script in our isolated world of the top frame, where page scripts can't interfere.</summary>
        public async Task<JToken> EvalIsolatedAsync(string js, int timeoutMs = 4000)
        {
            var tree = JObject.Parse(await Within(Core.CallDevToolsProtocolMethodAsync("Page.getFrameTree", "{}"), timeoutMs));
            var w = JObject.Parse(await Within(Core.CallDevToolsProtocolMethodAsync("Page.createIsolatedWorld", new JObject { ["frameId"] = tree["frameTree"]["frame"]["id"], ["worldName"] = World }.ToString()), timeoutMs));
            var r = JObject.Parse(await Within(Core.CallDevToolsProtocolMethodAsync("Runtime.evaluate", new JObject { ["expression"] = js, ["contextId"] = w["executionContextId"], ["returnByValue"] = true, ["awaitPromise"] = true }.ToString()), timeoutMs));
            if (r["exceptionDetails"] != null) throw new InvalidOperationException((string)r["exceptionDetails"]["exception"]?["description"] ?? "script failed");
            return r["result"]?["value"];
        }

        /// <summary>Notes the scroll position and whether there is unsent typing. False means "couldn't tell", which counts as busy.</summary>
        async Task<bool> CaptureAsync()
        {
            if (State == TabState.Frozen) return true; // captured on the way into freezing; the page can't have changed since
            try
            {
                var v = await EvalIsolatedAsync("({y:scrollY,d:typeof __szDirty==='function'?__szDirty():null})", 2000);
                if (v["d"].Type != JTokenType.Boolean) return false; // not being watched: can't tell
                var typed = (bool)v["d"] || await FramesTypedAsync(); lastScroll = (double)v["y"]; frozenDirty = typed; await ReadNavAsync(); return true;
            }
            catch (Exception ex) when (IsGone(ex) || ex is TimeoutException || ex is NullReferenceException || ex is ArgumentException) { return false; }
        }

        public bool HasUnsentTyping => frozenDirty;

        public async Task<bool> FreezeAsync()
        {
            if (State != TabState.Live || BusyReason() != null || !await CaptureAsync() || BusyReason() != null || Core == null) return false;
            try
            {
                if (!await Core.TrySuspendAsync()) return false;
                if (IsActive) { Show(); return false; }
                Core.MemoryUsageTargetLevel = CoreWebView2MemoryUsageTargetLevel.Low;
                State = TabState.Frozen; Notify(); return true;
            }
            catch (Exception ex) when (IsGone(ex) || ex is NullReferenceException) { return false; }
        }

        /// <summary>Releases the page's process and keeps everything needed to bring it back.</summary>
        public async Task<bool> SuspendAsync(bool manual = false, bool discardTyping = false)
        {
            if (BusyReason(manual) != null || !await CaptureAsync()) return false;
            if (frozenDirty && !discardTyping) return false;
            var bytes = await Memory.MemoryService.OwnBytesAsync(this);
            if (BusyReason(manual) != null) return false; // things may have changed while we measured
            BytesWhenSuspended = bytes; Release(); return true;
        }

        void Release()
        {
            var (all, i) = FullNav();
            if (all.Count > 0) { Url = all[i].url; back = all.Take(i).ToList(); forward = all.Skip(i + 1).ToList(); }
            live.Clear(); liveIndex = 0; restoreScroll = lastScroll;
            DropView(); State = TabState.Suspended; Loading = Audible = false; Notify(); Session.Changed();
        }

        void DropView()
        {
            var c = controller; controller = null; Core = null; frozenDirty = false; frames.Clear();
            try { c?.Close(); } catch (Exception ex) when (IsGone(ex)) { }
        }

        /// <summary>The engine died under us: keep the tab, drop the dead view.</summary>
        public void EngineLost()
        {
            creating = null; if (controller == null) return;
            Release();
        }

        public void Dispose()
        {
            closed = true;
            foreach (var p in Prompts.ToList()) Dismiss(p);
            DropView(); Changed = null;
        }

        // ---------- saving and restoring across launches ----------

        public SavedTab Save()
        {
            var (all, i) = FullNav(); var from = Math.Max(0, i - 25);
            return new SavedTab { url = Url, title = Title, pinned = Pinned, muted = Muted, nav = all.Skip(from).Take(50).ToList(), index = i - from, scroll = State == TabState.Suspended ? restoreScroll : lastScroll };
        }

        public void Restore(SavedTab t)
        {
            Url = t.url ?? ""; Title = t.title ?? ""; Pinned = t.pinned; Muted = t.muted; restoreScroll = t.scroll; Icon = Favicons.Get(Url);
            if (t.nav != null && t.index >= 0 && t.index < t.nav.Count) { back = t.nav.Take(t.index).ToList(); forward = t.nav.Skip(t.index + 1).ToList(); }
        }

        // ---------- things pages ask for ----------

        async void OnFavicon(object o, object e)
        {
            try
            {
                var url = Core.Source; if (string.IsNullOrEmpty(Core.FaviconUri)) { Icon = Favicons.Get(url); Notify(); return; }
                using (var s = await Core.GetFaviconAsync(CoreWebView2FaviconImageFormat.Png))
                {
                    if (s == null || Core == null || Omnibox.HostOf(Core.Source) != Omnibox.HostOf(url)) return;
                    var m = new MemoryStream(); await s.CopyToAsync(m); if (m.Length == 0) return;
                    Icon = Private ? Favicons.Decode(m.ToArray()) : Favicons.Store(url, m.ToArray()); Notify();
                }
            }
            catch (Exception ex) when (IsGone(ex) || ex is NullReferenceException || ex is IOException) { }
        }

        async void OnNewWindow(object o, CoreWebView2NewWindowRequestedEventArgs e)
        {
            e.Handled = true;
            if (e.Uri.StartsWith("starzline:", StringComparison.OrdinalIgnoreCase)) return;
            if (!e.IsUserInitiated && Settings.Current.blockPopups)
            {
                var url = e.Uri;
                Ask(new Prompt { Icon = "app-window", Text = "Blocked a pop-up from " + Omnibox.HostOf(Core.Source), Buttons = { ("Open it", () => Window.OpenTab(url, true, this), false) } });
                return;
            }
            var d = e.GetDeferral();
            try
            {
                var t = Window.OpenTab(null, !Native.OpenInBackground(), this); t.OpenedByPage = true;
                var c = await t.EnsureAsync(false); if (c != null) e.NewWindow = c;
            }
            catch (Exception ex) { Log.Error("New window", ex); }
            finally { d.Complete(); }
        }

        async void OnDownload(object o, CoreWebView2DownloadStartingEventArgs e)
        {
            e.Handled = true; // we show our own panel
            var d = e.GetDeferral();
            try
            {
                var name = Path.GetFileName(e.ResultFilePath); var path = Downloads.FreePath(Downloads.Folder, name);
                if (Settings.Current.askDownload)
                {
                    await Dispatcher.Yield(); // let the engine's callback return before opening a dialog
                    var dlg = new Microsoft.Win32.SaveFileDialog { FileName = Path.GetFileName(path), InitialDirectory = Downloads.Folder, Filter = "All files|*.*" };
                    if (dlg.ShowDialog(Window) != true) { e.Cancel = true; return; }
                    path = dlg.FileName;
                }
                e.ResultFilePath = path;
                ActiveDownloads++;
                Downloads.Track(e.DownloadOperation, Private, () => { ActiveDownloads--; Window?.DownloadFinished(this); });
                Window.DownloadStarted(this);
            }
            catch (Exception ex) { Log.Error("Download", ex); }
            finally { d.Complete(); }
        }

        void OnPermission(object o, CoreWebView2PermissionRequestedEventArgs e)
        {
            var kind = e.PermissionKind; string what, icon;
            switch (kind)
            {
                case CoreWebView2PermissionKind.Camera: what = "use your camera"; icon = "camera"; break;
                case CoreWebView2PermissionKind.Microphone: what = "use your microphone"; icon = "mic"; break;
                case CoreWebView2PermissionKind.Geolocation: what = "know your location"; icon = "map-pin"; break;
                case CoreWebView2PermissionKind.Notifications: what = "send notifications"; icon = "bell"; break;
                case CoreWebView2PermissionKind.ClipboardRead: what = "read your clipboard"; icon = "clipboard"; break;
                case CoreWebView2PermissionKind.MultipleAutomaticDownloads: what = "download several files"; icon = "download"; break;
                default: return; // the engine's own prompt or default covers the rarer kinds
            }
            var d = e.GetDeferral(); var done = false;
            e.SavesInProfile = !Private;
            void Answer(CoreWebView2PermissionState s)
            {
                if (done) return; done = true;
                if (s == CoreWebView2PermissionState.Allow && (kind == CoreWebView2PermissionKind.Camera || kind == CoreWebView2PermissionKind.Microphone)) UsingDevices = true;
                if (s == CoreWebView2PermissionState.Default) e.SavesInProfile = false;
                try { e.State = s == CoreWebView2PermissionState.Default ? CoreWebView2PermissionState.Deny : s; d.Complete(); } catch (Exception ex) when (IsGone(ex)) { }
            }
            Ask(new Prompt
            {
                Icon = icon, Text = Omnibox.HostOf(e.Uri) + " wants to " + what,
                Buttons = { ("Allow", () => Answer(CoreWebView2PermissionState.Allow), true), ("Block", () => Answer(CoreWebView2PermissionState.Deny), false) },
                Dismissed = () => Answer(CoreWebView2PermissionState.Default),
            });
        }

        public void Ask(Prompt p) { Prompts.Add(p); Later(Notify); }
        public void Dismiss(Prompt p) { if (Prompts.Remove(p)) { p.Dismissed?.Invoke(); Later(Notify); } }

        void OnProcessFailed(object o, CoreWebView2ProcessFailedEventArgs e)
        {
            Log.Write($"Process failed: {e.ProcessFailedKind} {e.Reason} exit {e.ExitCode}");
            switch (e.ProcessFailedKind)
            {
                case CoreWebView2ProcessFailedKind.BrowserProcessExited: Later(BrowserEngine.MarkLost); break;
                case CoreWebView2ProcessFailedKind.RenderProcessExited:
                    Later(() => { if (Core == null) return; lastScroll = 0; Release(); State = TabState.Crashed; Notify(); }); break;
                case CoreWebView2ProcessFailedKind.RenderProcessUnresponsive:
                    if (Prompts.Any(p => p.Icon == "clock")) break;
                    Ask(new Prompt { Icon = "clock", Text = "This page has stopped responding", Buttons = { ("Reload", () => Reload(), true), ("Close tab", () => Window.CloseTab(this), false) } }); break;
            }
        }
    }
}
