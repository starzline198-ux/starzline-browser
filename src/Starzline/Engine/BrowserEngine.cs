using System;
using System.Collections.Generic;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Microsoft.Web.WebView2.Core;
using Newtonsoft.Json.Linq;
using Starzline.Core;

namespace Starzline.Engine
{
    /// <summary>Owns the one WebView2 environment every window and tab shares.</summary>
    static class BrowserEngine
    {
        static Task<CoreWebView2Environment> env;
        public static CoreWebView2Environment Env { get; private set; }
        /// <summary>The engine's main process died. Every web view is gone and must be recreated.</summary>
        public static event Action Lost;

        public static string RuntimeVersion()
        {
            try { return CoreWebView2Environment.GetAvailableBrowserVersionString(); } catch { return null; }
        }

        public static Task<CoreWebView2Environment> GetAsync() => env ?? (env = CreateAsync());

        static async Task<CoreWebView2Environment> CreateAsync()
        {
            var scheme = new CoreWebView2CustomSchemeRegistration("starzline") { TreatAsSecure = true, HasAuthorityComponent = true };
            scheme.AllowedOrigins.Add("starzline://*");
            var o = new CoreWebView2EnvironmentOptions(
                // Chromium normally keeps one empty web process warm. Not doing so saves its memory.
                additionalBrowserArguments: "--disable-features=SpareRendererForSitePerProcess",
                customSchemeRegistrations: new List<CoreWebView2CustomSchemeRegistration> { scheme })
            {
                AreBrowserExtensionsEnabled = true, // Shield is delivered as a rules-only extension
                IsCustomCrashReportingEnabled = true, // crash dumps stay on this PC
            };
            try
            {
                var e = await CoreWebView2Environment.CreateAsync(null, AppPaths.Engine, o);
                e.BrowserProcessExited += (s, a) =>
                {
                    if (Env != e) return;
                    Env = null; env = null;
                    if (a.BrowserProcessExitKind == CoreWebView2BrowserProcessExitKind.Failed) Log.Write("Browser process ended unexpectedly");
                    Lost?.Invoke();
                };
                return Env = e;
            }
            catch { env = null; throw; }
        }

        /// <summary>Called when a view reports the browser process has gone, which can arrive before the environment event.</summary>
        public static void MarkLost() { if (Env == null) return; Env = null; env = null; Lost?.Invoke(); }

        public static async Task<CoreWebView2Controller> CreateControllerAsync(IntPtr hwnd, bool isPrivate, Color background)
        {
            var e = await GetAsync();
            var o = e.CreateCoreWebView2ControllerOptions();
            o.ProfileName = isPrivate ? "Private" : "Default";
            o.IsInPrivateModeEnabled = isPrivate;
            o.DefaultBackgroundColor = background;
            var c = await e.CreateCoreWebView2ControllerAsync(hwnd, o);
            await ApplyProfileAsync(c.CoreWebView2.Profile, isPrivate);
            return c;
        }

        static readonly HashSet<string> ready = new HashSet<string>();
        static object readyFor;

        static async Task ApplyProfileAsync(CoreWebView2Profile p, bool isPrivate)
        {
            if (readyFor != (object)Env) { ready.Clear(); readyFor = Env; }
            if (!ready.Add(p.ProfileName)) return;
            ApplySettings(p, isPrivate);
            if (!isPrivate) await Shield.SyncAsync(p);
        }

        public static void ApplySettings(CoreWebView2Profile p, bool isPrivate)
        {
            var s = Settings.Current;
            p.PreferredColorScheme = isPrivate || UI.Theme.IsDark ? CoreWebView2PreferredColorScheme.Dark : CoreWebView2PreferredColorScheme.Light;
            p.PreferredTrackingPreventionLevel = isPrivate ? CoreWebView2TrackingPreventionLevel.Strict
                : s.tracking == "off" ? CoreWebView2TrackingPreventionLevel.None
                : s.tracking == "basic" ? CoreWebView2TrackingPreventionLevel.Basic
                : s.tracking == "strict" ? CoreWebView2TrackingPreventionLevel.Strict : CoreWebView2TrackingPreventionLevel.Balanced;
            p.IsPasswordAutosaveEnabled = !isPrivate && s.savePasswords;
            p.IsGeneralAutofillEnabled = !isPrivate && s.autofill;
        }
    }

    /// <summary>
    /// The built-in ad and tracker blocker. The rules are evaluated by the engine itself, so there is no
    /// background script. Turning it off for a site is written into the rules and the engine reloads them.
    /// </summary>
    static class Shield
    {
        const string Name = "Starzline Shield";
        static string Dir => Path.Combine(AppPaths.Data, "Shield");
        static readonly System.Threading.SemaphoreSlim Gate = new System.Threading.SemaphoreSlim(1);
        public static bool Working { get; private set; }

        static string Stamp()
        {
            var src = Source; var f = new FileInfo(Path.Combine(src, "rules.json"));
            return f.Length + "|" + f.LastWriteTimeUtc.Ticks + "|" + string.Join(",", Settings.Current.shieldOff);
        }
        static string Source => Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "shield");

        public static async Task SyncAsync(CoreWebView2Profile p)
        {
            await Gate.WaitAsync();
            try
            {
                var installed = (await p.GetBrowserExtensionsAsync()).Where(x => x.Name == Name).ToList();
                if (!Settings.Current.shield) { foreach (var x in installed) await x.RemoveAsync(); Working = false; return; }
                var stampFile = Path.Combine(Dir, "stamp.txt"); var stamp = Stamp();
                if (installed.Count == 1 && installed[0].IsEnabled && File.Exists(stampFile) && File.ReadAllText(stampFile) == stamp) { Working = true; return; }
                foreach (var x in installed) await x.RemoveAsync();
                var off = Settings.Current.shieldOff.ToList();
                await Task.Run(() => Build(off));
                await p.AddBrowserExtensionAsync(Dir);
                File.WriteAllText(stampFile, stamp); Working = true;
            }
            catch (Exception ex) { Working = false; Log.Error("Shield", ex); }
            finally { Gate.Release(); }
        }

        static void Build(List<string> off)
        {
            Directory.CreateDirectory(Dir);
            File.Copy(Path.Combine(Source, "manifest.json"), Path.Combine(Dir, "manifest.json"), true);
            var rules = File.ReadAllText(Path.Combine(Source, "rules.json"));
            if (off.Count > 0)
            {
                // one top-priority rule lets everything through on pages where Shield is off
                var allow = new JObject
                {
                    ["id"] = 29999, ["priority"] = 100, ["action"] = new JObject { ["type"] = "allowAllRequests" },
                    ["condition"] = new JObject { ["requestDomains"] = new JArray(off), ["resourceTypes"] = new JArray("main_frame") },
                };
                rules = "[" + allow.ToString(Newtonsoft.Json.Formatting.None) + "," + rules.TrimStart().Substring(1);
            }
            File.WriteAllText(Path.Combine(Dir, "rules.json"), rules);
        }
    }
}
