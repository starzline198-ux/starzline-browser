using System;
using System.Linq;
using System.Threading.Tasks;
using System.Windows.Threading;
using Starzline.Core;
using Starzline.Engine;

namespace Starzline.Memory
{
    /// <summary>
    /// Puts background tabs to sleep in two steps.
    ///   1. Freeze: scripts stop and Windows may reclaim the page's memory. Coming back is instant.
    ///   2. Suspend: the page's process is released. Coming back reloads the page where you left it.
    /// The timer only runs while there is something that could be put to sleep.
    /// </summary>
    static class TabLifecycle
    {
        static readonly DispatcherTimer timer = new DispatcherTimer(DispatcherPriority.Background) { Interval = TimeSpan.FromSeconds(10) };
        static bool busy; static DateTime lastSample;

        static TabLifecycle() { timer.Tick += async (s, e) => await TickAsync(); }

        public static void Wake() { if (!timer.IsEnabled && App.AllTabs.Any(t => t.Core != null && !t.IsActive)) timer.Start(); }

        static async Task TickAsync()
        {
            if (busy) return; busy = true;
            try
            {
                var set = Settings.Current; var max = set.memoryMode == "maximum";
                var background = App.AllTabs.Where(t => t.Core != null && !t.IsActive).OrderBy(t => t.LastActive).ToList();
                if (background.Count == 0) { timer.Stop(); return; }
                var (total, available) = MemoryProbe.System();
                var tight = available < total * 0.12; // Windows is close to paging
                var freezeAfter = TimeSpan.FromSeconds(max ? 15 : 60);
                var suspendAfter = TimeSpan.FromMinutes(max ? Math.Min(2, set.suspendMinutes) : set.suspendMinutes);
                if (tight && suspendAfter > TimeSpan.FromMinutes(1)) suspendAfter = TimeSpan.FromMinutes(1);
                foreach (var t in background)
                {
                    var idle = DateTime.UtcNow - t.LastActive;
                    if (set.suspendEnabled && idle >= suspendAfter && await t.SuspendAsync()) continue;
                    if (set.freezeEnabled && idle >= freezeAfter && t.State == TabState.Live) await t.FreezeAsync();
                }
                if (DateTime.UtcNow - lastSample > TimeSpan.FromMinutes(1)) { lastSample = DateTime.UtcNow; await MemoryService.MeasureAsync(); }
            }
            catch (Exception ex) { Log.Error("Tab lifecycle", ex); }
            finally { busy = false; }
        }

        public static async Task<int> SuspendAllAsync()
        {
            var n = 0; foreach (var t in App.AllTabs.Where(t => t.Core != null && !t.IsActive).ToList()) if (await t.SuspendAsync()) n++;
            return n;
        }
    }
}
