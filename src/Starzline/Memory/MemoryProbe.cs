using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;

namespace Starzline.Memory
{
    struct ProcInfo { public int Pid, Parent; public long Created, PrivateWorkingSet, WorkingSet, Commit, CpuTime; }

    /// <summary>
    /// Reads real memory figures from Windows. "Private working set" is the number Task Manager shows:
    /// physical RAM only that process is using.
    /// </summary>
    static class MemoryProbe
    {
        [DllImport("ntdll.dll")] static extern int NtQuerySystemInformation(int cls, IntPtr buf, int len, out int needed);
        [StructLayout(LayoutKind.Sequential)] struct MEMORYSTATUSEX { public int len; public int load; public ulong total, avail, tp, ap, tv, av, ex; }
        [DllImport("kernel32.dll")] static extern bool GlobalMemoryStatusEx(ref MEMORYSTATUSEX s);
        static int size = 512 * 1024;

        public static Dictionary<int, ProcInfo> AllProcesses()
        {
            for (var attempt = 0; attempt < 6; attempt++)
            {
                var buf = Marshal.AllocHGlobal(size);
                try
                {
                    var rc = NtQuerySystemInformation(5, buf, size, out var needed);
                    if (rc != 0) { size = Math.Max(size, needed) + 128 * 1024; continue; }
                    // offsets are for SYSTEM_PROCESS_INFORMATION on 64-bit Windows
                    var map = new Dictionary<int, ProcInfo>(); var p = buf;
                    while (true)
                    {
                        var i = new ProcInfo
                        {
                            PrivateWorkingSet = Marshal.ReadInt64(p, 8), Created = Marshal.ReadInt64(p, 32),
                            CpuTime = Marshal.ReadInt64(p, 40) + Marshal.ReadInt64(p, 48),
                            Pid = (int)Marshal.ReadInt64(p, 80), Parent = (int)Marshal.ReadInt64(p, 88),
                            WorkingSet = Marshal.ReadInt64(p, 144), Commit = Marshal.ReadInt64(p, 200),
                        };
                        map[i.Pid] = i;
                        var next = Marshal.ReadInt32(p, 0); if (next == 0) return map;
                        p = IntPtr.Add(p, next);
                    }
                }
                finally { Marshal.FreeHGlobal(buf); }
            }
            return new Dictionary<int, ProcInfo>();
        }

        /// <summary>A process and everything it started, directly or not.</summary>
        public static List<ProcInfo> Tree(Dictionary<int, ProcInfo> all, params int[] roots)
        {
            var seen = new HashSet<int>(); var result = new List<ProcInfo>(); var queue = new Queue<int>(roots);
            while (queue.Count > 0)
            {
                var id = queue.Dequeue();
                if (!all.TryGetValue(id, out var me) || !seen.Add(id)) continue;
                result.Add(me);
                foreach (var c in all.Values) if (c.Parent == id && c.Created >= me.Created) queue.Enqueue(c.Pid); // a parent id can be reused
            }
            return result;
        }

        public static (long total, long available) System()
        {
            var s = new MEMORYSTATUSEX { len = 64 }; GlobalMemoryStatusEx(ref s); return ((long)s.total, (long)s.avail);
        }
    }
}
