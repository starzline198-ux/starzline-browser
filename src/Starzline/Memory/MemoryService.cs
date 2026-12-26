using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Threading.Tasks;
using Microsoft.Web.WebView2.Core;
using Starzline.Core;
using Starzline.Engine;

namespace Starzline.Memory
{
    sealed class ProcRow { public int pid; public string kind; public long bytes; public double cpu; public List<int> tabs = new List<int>(); }
    sealed class TabRow { public int id; public long bytes; public bool shared; }
    sealed class Snapshot
    {
        public long total, ramTotal, ramAvailable, time;
        public List<ProcRow> processes = new List<ProcRow>();
        public Dictionary<int, TabRow> tabs = new Dictionary<int, TabRow>();
    }
    sealed class Sample { public long time, bytes; public int live, suspended; }

    /// <summary>Joins Windows' memory figures to the engine's list of which process draws which tab.</summary>
    static class MemoryService
    {
        public static readonly List<Sample> Samples = new List<Sample>();
        static Dictionary<int, long> lastCpu = new Dictionary<int, long>(); static long lastCpuAt;

        public static async Task<Snapshot> MeasureAsync(bool record = true)
        {
            var snap = new Snapshot { time = History.Now };
            (snap.ramTotal, snap.ramAvailable) = MemoryProbe.System();
            var kinds = new Dictionary<int, CoreWebView2ProcessKind>(); var owners = new Dictionary<int, HashSet<int>>();
            var tabs = App.AllTabs.Where(t => t.Core != null).ToList();
            var roots = new List<int> { Process.GetCurrentProcess().Id };
            if (BrowserEngine.Env != null)
            {
                try
                {
                    var byFrame = new Dictionary<uint, int>();
                    foreach (var t in tabs) byFrame[t.Core.FrameId] = t.Id;
                    foreach (var p in await BrowserEngine.Env.GetProcessExtendedInfosAsync())
                    {
                        kinds[p.ProcessInfo.ProcessId] = p.ProcessInfo.Kind;
                        if (p.ProcessInfo.Kind == CoreWebView2ProcessKind.Browser) roots.Add(p.ProcessInfo.ProcessId);
                        foreach (var frame in p.AssociatedFrameInfos)
                        {
                            var top = frame; while (top.ParentFrameInfo != null) top = top.ParentFrameInfo;
                            if (!byFrame.TryGetValue(top.FrameId, out var id)) continue;
                            if (!owners.TryGetValue(p.ProcessInfo.ProcessId, out var set)) owners[p.ProcessInfo.ProcessId] = set = new HashSet<int>();
                            set.Add(id);
                        }
                    }
                }
                catch (Exception ex) { Log.Error("Process list", ex); }
            }
            var all = await Task.Run(() => MemoryProbe.AllProcesses());
            var self = roots[0]; var now = Stopwatch.GetTimestamp(); var elapsed = lastCpuAt == 0 ? 0 : (now - lastCpuAt) * 1e7 / Stopwatch.Frequency; var cpu = new Dictionary<int, long>();
            foreach (var p in MemoryProbe.Tree(all, roots.ToArray()))
            {
                var row = new ProcRow
                {
                    pid = p.Pid, bytes = p.PrivateWorkingSet, tabs = owners.TryGetValue(p.Pid, out var o) ? o.ToList() : new List<int>(),
                    kind = p.Pid == self ? "app" : kinds.TryGetValue(p.Pid, out var k) ? k.ToString().ToLowerInvariant() : "helper",
                };
                cpu[p.Pid] = p.CpuTime;
                if (elapsed > 0 && lastCpu.TryGetValue(p.Pid, out var before)) row.cpu = Math.Round((p.CpuTime - before) / elapsed / Environment.ProcessorCount * 100, 1);
                snap.processes.Add(row); snap.total += row.bytes;
                foreach (var id in row.tabs)
                {
                    if (!snap.tabs.TryGetValue(id, out var t)) snap.tabs[id] = t = new TabRow { id = id };
                    t.bytes += row.bytes; t.shared |= row.tabs.Count > 1;
                }
            }
            lastCpu = cpu; lastCpuAt = now;
            if (record) Record(snap);
            return snap;
        }

        static void Record(Snapshot s)
        {
            if (Samples.Count > 0 && s.time - Samples[Samples.Count - 1].time < 1500) return;
            Samples.Add(new Sample { time = s.time, bytes = s.total, live = App.AllTabs.Count(t => t.Core != null), suspended = App.AllTabs.Count(t => t.Core == null) });
            if (Samples.Count > 720) Samples.RemoveRange(0, Samples.Count - 720);
        }

        /// <summary>Memory only this tab is using. 0 when its process is shared, because then we can't say how much is its own.</summary>
        public static async Task<long> OwnBytesAsync(BrowserTab t)
        {
            var s = await MeasureAsync(false);
            return s.tabs.TryGetValue(t.Id, out var r) && !r.shared ? r.bytes : 0;
        }
    }
}
