using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.IO.Pipes;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using Starzline.Core;
using Starzline.Engine;
using Starzline.UI;

namespace Starzline
{
    sealed class App : Application
    {
        public static readonly List<MainWindow> Windows = new List<MainWindow>();
        public static MainWindow LastActive;
        public static IEnumerable<BrowserTab> AllTabs => Windows.SelectMany(w => w.Tabs);
        public static string Version => typeof(App).Assembly.GetName().Version.ToString(3);
        static string channel;

        [STAThread]
        static int Main(string[] args)
        {
            string dir = null; var isPrivate = false; var urls = new List<string>();
            foreach (var a in args)
                if (a.StartsWith("--data-dir=")) dir = a.Substring(11).Trim('"'); else if (a == "--private") isPrivate = true; else if (!a.StartsWith("--")) urls.Add(a);
            AppPaths.Init(dir);
            using (var sha = SHA1.Create()) channel = "Starzline-" + BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(AppPaths.Data.ToLowerInvariant() + Environment.UserName))).Replace("-", "").Substring(0, 20);
            using (var mutex = new Mutex(true, "Local\\" + channel, out var first))
            {
                if (!first && Forward(isPrivate, urls)) return 0; // already running: hand it over
                if (!first) try { first = mutex.WaitOne(8000); } catch (AbandonedMutexException) { }
                try { Native.SetCurrentProcessExplicitAppUserModelID("Starzline.Browser"); } catch { }
                System.Runtime.ProfileOptimization.SetProfileRoot(AppPaths.Data); System.Runtime.ProfileOptimization.StartProfile("startup.jit");
                using (new Mutex(false, "StarzlineBrowserRunning")) return new App().Start(isPrivate, urls); // the name the installer looks for
            }
        }

        int Start(bool isPrivate, List<string> urls)
        {
            ShutdownMode = ShutdownMode.OnExplicitShutdown;
            AppDomain.CurrentDomain.UnhandledException += (s, e) => { Log.Write("Fatal: " + e.ExceptionObject); try { Core.Session.Save(false); } catch { } };
            DispatcherUnhandledException += (s, e) => { Log.Error("Unhandled", e.Exception); e.Handled = !(e.Exception is OutOfMemoryException); }; // one broken action shouldn't close every tab
            TaskScheduler.UnobservedTaskException += (s, e) => { Log.Error("Task", e.Exception); e.SetObserved(); };
            Settings.Load(); Bookmarks.Load(); History.Open(); Downloads.Load(); Core.Session.Load();
            Resources.MergedDictionaries.Add(new ResourceDictionary { Source = new Uri("pack://application:,,,/UI/Styles.xaml") }); Theme.Init();
            BrowserEngine.Lost += () => Dispatcher.BeginInvoke((Action)(() => { foreach (var w in Windows.ToList()) w.EngineLost(); }));
            Core.Session.Collect = Collect;
            Startup += (s, e) => { Open(isPrivate, urls); Listen(); try { Native.RegisterApplicationRestart("--restarted", 0); } catch { } };
            SessionEnding += (s, e) => { Core.Session.Save(true); FlushAll(); };
            var code = Run(); FlushAll(); History.Close(); return code;
        }

        static void FlushAll() { Settings.Flush(); Bookmarks.Flush(); Downloads.Flush(); }

        void Open(bool isPrivate, List<string> urls)
        {
            var set = Settings.Current; var prev = Core.Session.Previous; var had = prev.windows.Where(w => w.tabs.Count > 0).ToList();
            if (isPrivate) { OpenWindow(true, urls.FirstOrDefault()); return; }
            if (!set.welcomeDone) { var w = OpenWindow(false, "starzline://welcome/"); foreach (var u in urls) w.OpenTab(Omnibox.Resolve(u).Url, false); return; }
            if (had.Count > 0 && set.startup == "restore")
            {
                foreach (var sw in had) Restore(sw); foreach (var u in urls) Windows[0].OpenTab(Omnibox.Resolve(u).Url, true); return;
            }
            var win = OpenWindow(false, urls.Count > 0 ? Omnibox.Resolve(urls[0]).Url : set.startup == "home" ? null : "starzline://newtab/"); foreach (var u in urls.Skip(1)) win.OpenTab(Omnibox.Resolve(u).Url, false);
            if (had.Count > 0 && !prev.clean) win.ActiveTab.Ask(new Prompt { Stays = true, Icon = "history", Text = "Starzline didn't close properly last time.", Buttons = { ("Restore tabs", () => { foreach (var sw in had) Restore(sw); }, true) } });
        }

        static void Restore(SavedWindow sw)
        {
            var w = Create(false); foreach (var t in sw.tabs) w.OpenTab(null, false, null, t, w.Tabs.Count); w.Activate(w.Tabs[Math.Max(0, Math.Min(sw.active, w.Tabs.Count - 1))]);
        }

        static MainWindow Create(bool isPrivate) { var w = new MainWindow(isPrivate); Windows.Add(w); LastActive = w; w.Show(); return w; }

        public static MainWindow OpenWindow(bool isPrivate, string url = null)
        {
            var w = Create(isPrivate); w.OpenTab(url ?? (isPrivate ? "starzline://private/" : w.HomeUrl), true); if (url == null) w.Run("focusAddress"); return w;
        }

        static List<SavedWindow> Collect() => Windows.Where(w => !w.Private && w.Tabs.Count > 0).Select(w => new SavedWindow { tabs = w.Tabs.Where(t => t.Url != "" && !t.Url.StartsWith("starzline://welcome")).Select(t => t.Save()).ToList(), active = Math.Max(0, w.Tabs.IndexOf(w.ActiveTab)) }).ToList();

        static bool quitting;
        /// <summary>Called while the window's tabs still exist.</summary>
        public static void WindowClosing(MainWindow w)
        {
            if (!w.Private && !quitting && Windows.Count(x => !x.Private) == 1) { Core.Session.Save(true); Core.Session.Collect = Windows.Count > 1 ? Core.Session.Collect : null; }
            Windows.Remove(w); if (LastActive == w) LastActive = Windows.LastOrDefault();
            if (w.Private && !Windows.Any(x => x.Private)) Downloads.ForgetPrivate();
            if (Windows.Count == 0) { Core.Session.Collect = null; w.Closed += (s, e) => Current.Shutdown(); }
        }
        public static void Quit()
        {
            Core.Session.Save(true); var keep = Core.Session.Collect; Core.Session.Collect = null; quitting = true;
            foreach (var w in Windows.ToList()) { w.Close(); if (Windows.Contains(w)) { quitting = false; Core.Session.Collect = keep; return; } }
        }

        // ---------- one running copy: links opened from other programs arrive here ----------

        static bool Forward(bool isPrivate, List<string> urls)
        {
            for (var n = 0; n < 3; n++)
                try
                {
                    using (var p = new NamedPipeClientStream(".", channel, PipeDirection.Out)) { p.Connect(1500); using (var w = new StreamWriter(p, new UTF8Encoding(false))) { w.WriteLine(isPrivate ? "private" : "normal"); foreach (var u in urls) w.WriteLine(File.Exists(u) ? Path.GetFullPath(u) : u); } return true; }
                }
                catch (Exception ex) when (ex is TimeoutException || ex is IOException || ex is UnauthorizedAccessException) { }
            return false;
        }

        void Listen() => Task.Run(async () =>
        {
            var sec = new PipeSecurity(); sec.AddAccessRule(new PipeAccessRule(System.Security.Principal.WindowsIdentity.GetCurrent().User, PipeAccessRights.FullControl, System.Security.AccessControl.AccessControlType.Allow));
            while (true)
                try
                {
                    using (var p = new NamedPipeServerStream(channel, PipeDirection.In, 1, PipeTransmissionMode.Byte, PipeOptions.Asynchronous, 0, 0, sec))
                    {
                        await p.WaitForConnectionAsync(); string[] lines; using (var r = new StreamReader(p, Encoding.UTF8)) lines = (await r.ReadToEndAsync()).Split(new[] { '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries);
                        if (lines.Length > 0) Dispatcher.BeginInvoke((Action)(() => Receive(lines[0] == "private", lines.Skip(1).ToList())));
                    }
                }
                catch (Exception ex) { Log.Error("Listener", ex); await Task.Delay(1000); }
        });

        static void Receive(bool isPrivate, List<string> urls)
        {
            if (isPrivate) { OpenWindow(true, urls.Count > 0 ? Omnibox.Resolve(urls[0]).Url : null); return; }
            var w = LastActive != null && !LastActive.Private ? LastActive : Windows.LastOrDefault(x => !x.Private); if (w == null || urls.Count == 0) { w = OpenWindow(false, urls.Count > 0 ? Omnibox.Resolve(urls[0]).Url : null); urls = urls.Skip(1).ToList(); }
            foreach (var u in urls) w.OpenTab(Omnibox.Resolve(u).Url, true); if (w.WindowState == WindowState.Minimized) w.WindowState = WindowState.Normal; w.Activate(); Native.SetForegroundWindow(w.Handle);
        }
    }
}
