using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Microsoft.Web.WebView2.Core;
using Newtonsoft.Json;

namespace Starzline.Core
{
    sealed class DownloadItem
    {
        public string id = Guid.NewGuid().ToString("N");
        public string url, path, error;
        public long total, received, time = History.Now;
        public string state = "active";            // active | paused | done | failed | cancelled
        [JsonIgnore] public double speed;
        [JsonIgnore] public bool canResume, isPrivate;
        [JsonIgnore] public CoreWebView2DownloadOperation Op;
        [JsonIgnore] public long LastBytes, LastTick;
        [JsonIgnore] public string Name => Path.GetFileName(path ?? "") ?? "";
        [JsonIgnore] public bool Running => state == "active" || state == "paused";
    }

    static class Downloads
    {
        static JsonFile<List<DownloadItem>> file;
        static readonly List<DownloadItem> session = new List<DownloadItem>(); // private downloads, never written to disk
        public static event Action Changed;

        public static void Load()
        {
            file = new JsonFile<List<DownloadItem>>(AppPaths.File("downloads.json"));
            foreach (var d in file.Value.Where(d => d.Running)) { d.state = "failed"; d.error = "Starzline closed before this finished"; }
        }
        public static void Flush() => file.Flush();
        public static IEnumerable<DownloadItem> All => session.Concat(file.Value).OrderByDescending(d => d.time);
        public static IEnumerable<DownloadItem> Active => All.Where(d => d.state == "active");
        public static DownloadItem Find(string id) => All.FirstOrDefault(d => d.id == id);
        static void Touch(DownloadItem d) { if (!d.isPrivate) file.Changed(); Changed?.Invoke(); }

        public static string Folder
        {
            get
            {
                var p = Settings.Current.downloadPath;
                if (!string.IsNullOrWhiteSpace(p) && Directory.Exists(p)) return p;
                return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Downloads");
            }
        }

        public static string FreePath(string folder, string name)
        {
            var p = Path.Combine(folder, name); var n = 1;
            while (File.Exists(p) || File.Exists(p + ".crdownload"))
                p = Path.Combine(folder, Path.GetFileNameWithoutExtension(name) + " (" + n++ + ")" + Path.GetExtension(name));
            return p;
        }

        public static DownloadItem Track(CoreWebView2DownloadOperation op, bool isPrivate, Action finished)
        {
            var d = new DownloadItem { url = op.Uri, path = op.ResultFilePath, total = (long)(op.TotalBytesToReceive ?? 0), Op = op, isPrivate = isPrivate, LastTick = Environment.TickCount };
            (isPrivate ? session : file.Value).Insert(0, d);
            op.BytesReceivedChanged += (s, e) =>
            {
                d.received = op.BytesReceived; if (op.TotalBytesToReceive is ulong t) d.total = (long)t;
                var dt = unchecked(Environment.TickCount - (int)d.LastTick);
                if (dt < 500) return; // enough for a smooth number, without redrawing on every packet
                var now = (d.received - d.LastBytes) * 1000.0 / dt; d.speed = d.speed == 0 ? now : d.speed * .6 + now * .4;
                d.LastBytes = d.received; d.LastTick = Environment.TickCount; Changed?.Invoke();
            };
            op.StateChanged += (s, e) =>
            {
                d.received = op.BytesReceived; d.speed = 0;
                if (op.State == CoreWebView2DownloadState.Completed) { d.state = "done"; d.total = d.received; }
                else if (op.State == CoreWebView2DownloadState.Interrupted)
                {
                    var r = op.InterruptReason; d.canResume = op.CanResume;
                    if (r == CoreWebView2DownloadInterruptReason.UserPaused) d.state = "paused";
                    else if (r == CoreWebView2DownloadInterruptReason.UserCanceled) d.state = "cancelled";
                    else { d.state = "failed"; d.error = Explain(r); }
                }
                else d.state = "active";
                if (!d.Running) { if (!d.canResume) d.Op = null; finished(); }
                Touch(d);
            };
            Touch(d); return d;
        }

        /// <summary>Saves a file Orb made and lists it with the other downloads.</summary>
        public static string SaveMade(string name, byte[] bytes)
        {
            var p = FreePath(Folder, name); File.WriteAllBytes(p, bytes); var d = new DownloadItem { path = p, url = "", total = bytes.Length, received = bytes.Length, state = "done" }; file.Value.Insert(0, d); Touch(d); return p;
        }

        static string Explain(CoreWebView2DownloadInterruptReason r)
        {
            var n = r.ToString();
            if (n == "FileNoSpace") return "Not enough disk space";
            if (n == "FileAccessDenied") return "Windows won't let Starzline save in that folder";
            if (n == "FileMalicious" || n == "FileBlockedByPolicy" || n == "FileSecurityCheckFailed") return "Blocked because it looks dangerous";
            if (n.StartsWith("Network")) return "The connection was lost";
            if (n.StartsWith("Server")) return "The website stopped sending the file";
            return "Didn't finish";
        }

        public static void Do(string id, string action)
        {
            var d = Find(id); if (d == null) return;
            switch (action)
            {
                case "pause": d.Op?.Pause(); d.state = "paused"; break;
                case "resume": d.Op?.Resume(); d.state = "active"; d.LastTick = Environment.TickCount; d.LastBytes = d.received; break;
                case "cancel": if (d.Op != null) d.Op.Cancel(); d.state = "cancelled"; break;
                case "open": if (File.Exists(d.path)) Shell.OpenFile(d.path); else { d.error = "This file was moved or deleted"; } break;
                case "folder": Shell.ShowInFolder(d.path); break;
                case "remove": if (!d.Running) { session.Remove(d); file.Value.Remove(d); } break;
            }
            Touch(d);
        }

        public static void ClearFinished() { session.RemoveAll(d => !d.Running); file.Value.RemoveAll(d => !d.Running); file.Changed(); Changed?.Invoke(); }
        public static void ForgetPrivate() { session.RemoveAll(d => !d.Running); Changed?.Invoke(); }
        public static int Import(IEnumerable<DownloadItem> items)
        {
            var have = new HashSet<string>(file.Value.Select(d => d.path + d.time)); var n = 0;
            foreach (var d in items) if (have.Add(d.path + d.time)) { file.Value.Add(d); n++; }
            file.Changed(); Changed?.Invoke(); return n;
        }
    }

    static class Shell
    {
        // Opening these runs code, so Windows' own "are you sure" check is left to handle them via the normal shell verb.
        public static void OpenFile(string path)
        {
            try { System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo(path) { UseShellExecute = true }); } catch (Exception ex) { Log.Error("Open file", ex); }
        }
        public static void ShowInFolder(string path)
        {
            try
            {
                if (File.Exists(path)) System.Diagnostics.Process.Start("explorer.exe", "/select,\"" + path + "\"");
                else System.Diagnostics.Process.Start("explorer.exe", "\"" + (Directory.Exists(Path.GetDirectoryName(path)) ? Path.GetDirectoryName(path) : Downloads.Folder) + "\"");
            }
            catch (Exception ex) { Log.Error("Show folder", ex); }
        }
        public static void OpenUri(string uri)
        {
            try { System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo(uri) { UseShellExecute = true }); } catch (Exception ex) { Log.Error("Open uri", ex); }
        }
        public static string Size(double b) => b >= 1 << 30 ? (b / (1 << 30)).ToString("0.0") + " GB" : b >= 1 << 20 ? (b / (1 << 20)).ToString(b >= 100 << 20 ? "0" : "0.0") + " MB" : b >= 1024 ? (b / 1024).ToString("0") + " KB" : (int)b + " bytes";
    }
}
