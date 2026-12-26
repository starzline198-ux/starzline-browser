using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

namespace Starzline.Core
{
    /// <summary>A very small wrapper over the SQLite that ships inside Windows, so we carry no database of our own.</summary>
    sealed class Sqlite : IDisposable
    {
        const string Dll = "winsqlite3.dll";
        const CallingConvention Std = CallingConvention.StdCall;
        [DllImport(Dll, CallingConvention = Std)] static extern int sqlite3_open_v2(byte[] file, out IntPtr db, int flags, IntPtr vfs);
        [DllImport(Dll, CallingConvention = Std)] static extern int sqlite3_close_v2(IntPtr db);
        [DllImport(Dll, CallingConvention = Std)] static extern int sqlite3_busy_timeout(IntPtr db, int ms);
        [DllImport(Dll, CallingConvention = Std)] static extern int sqlite3_prepare_v2(IntPtr db, byte[] sql, int n, out IntPtr stmt, IntPtr tail);
        [DllImport(Dll, CallingConvention = Std)] static extern int sqlite3_step(IntPtr stmt);
        [DllImport(Dll, CallingConvention = Std)] static extern int sqlite3_finalize(IntPtr stmt);
        [DllImport(Dll, CallingConvention = Std)] static extern int sqlite3_reset(IntPtr stmt);
        [DllImport(Dll, CallingConvention = Std)] static extern int sqlite3_bind_text(IntPtr stmt, int i, byte[] v, int n, IntPtr free);
        [DllImport(Dll, CallingConvention = Std)] static extern int sqlite3_bind_int64(IntPtr stmt, int i, long v);
        [DllImport(Dll, CallingConvention = Std)] static extern int sqlite3_bind_null(IntPtr stmt, int i);
        [DllImport(Dll, CallingConvention = Std)] static extern IntPtr sqlite3_column_text(IntPtr stmt, int i);
        [DllImport(Dll, CallingConvention = Std)] static extern int sqlite3_column_bytes(IntPtr stmt, int i);
        [DllImport(Dll, CallingConvention = Std)] static extern long sqlite3_column_int64(IntPtr stmt, int i);
        [DllImport(Dll, CallingConvention = Std)] static extern IntPtr sqlite3_errmsg(IntPtr db);
        [DllImport(Dll, CallingConvention = Std)] static extern int sqlite3_changes(IntPtr db);
        static readonly IntPtr Transient = new IntPtr(-1);

        IntPtr db;

        public Sqlite(string path, bool readOnly = false)
        {
            if (sqlite3_open_v2(Utf8(path), out db, readOnly ? 1 : 6, IntPtr.Zero) != 0)
            {
                var msg = Error(); Dispose(); throw new InvalidOperationException("Can't open database: " + msg);
            }
            sqlite3_busy_timeout(db, 2000);
        }

        static byte[] Utf8(string s) => Encoding.UTF8.GetBytes(s + "\0");
        string Error() => db == IntPtr.Zero ? "out of memory" : Text(sqlite3_errmsg(db), -1);
        static string Text(IntPtr p, int len)
        {
            if (p == IntPtr.Zero) return null;
            if (len < 0) { len = 0; while (Marshal.ReadByte(p, len) != 0) len++; }
            var b = new byte[len]; Marshal.Copy(p, b, 0, len); return Encoding.UTF8.GetString(b);
        }

        public readonly struct Row
        {
            readonly IntPtr s;
            public Row(IntPtr s) { this.s = s; }
            public string Str(int i) => Text(sqlite3_column_text(s, i), sqlite3_column_bytes(s, i)) ?? "";
            public long Int(int i) => sqlite3_column_int64(s, i);
        }

        IntPtr Prepare(string sql)
        {
            if (sqlite3_prepare_v2(db, Utf8(sql), -1, out var st, IntPtr.Zero) != 0) throw new InvalidOperationException(Error());
            return st;
        }

        static void Bind(IntPtr st, object[] args)
        {
            for (var i = 0; i < args.Length; i++)
            {
                switch (args[i])
                {
                    case null: sqlite3_bind_null(st, i + 1); break;
                    case string s: var b = Encoding.UTF8.GetBytes(s); sqlite3_bind_text(st, i + 1, b, b.Length, Transient); break;
                    default: sqlite3_bind_int64(st, i + 1, Convert.ToInt64(args[i])); break;
                }
            }
        }

        public int Run(string sql, params object[] args)
        {
            var st = Prepare(sql);
            try
            {
                Bind(st, args);
                int rc; while ((rc = sqlite3_step(st)) == 100) { }
                if (rc != 101) throw new InvalidOperationException(Error());
                return sqlite3_changes(db);
            }
            finally { sqlite3_finalize(st); }
        }

        /// <summary>Runs one statement for many rows inside a transaction.</summary>
        public int RunMany(string sql, IEnumerable<object[]> rows)
        {
            var n = 0; Run("BEGIN");
            var st = Prepare(sql);
            try
            {
                foreach (var r in rows)
                {
                    Bind(st, r);
                    if (sqlite3_step(st) != 101) throw new InvalidOperationException(Error());
                    n += sqlite3_changes(db); sqlite3_reset(st);
                }
                sqlite3_finalize(st); st = IntPtr.Zero; Run("COMMIT"); return n;
            }
            catch { if (st != IntPtr.Zero) sqlite3_finalize(st); Run("ROLLBACK"); throw; }
        }

        public List<T> Query<T>(string sql, Func<Row, T> map, params object[] args)
        {
            var list = new List<T>(); var st = Prepare(sql);
            try
            {
                Bind(st, args);
                int rc; while ((rc = sqlite3_step(st)) == 100) list.Add(map(new Row(st)));
                if (rc != 101) throw new InvalidOperationException(Error());
                return list;
            }
            finally { sqlite3_finalize(st); }
        }

        public void Dispose() { if (db != IntPtr.Zero) { sqlite3_close_v2(db); db = IntPtr.Zero; } }
    }
}
