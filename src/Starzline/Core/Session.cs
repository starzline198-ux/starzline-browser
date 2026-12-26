using System;
using System.Collections.Generic;

namespace Starzline.Core
{
    sealed class NavEntry { public string url; public string title; }
    sealed class SavedTab
    {
        public string url, title;
        public bool pinned, muted;
        public List<NavEntry> nav = new List<NavEntry>();
        public int index;
        public double scroll;
    }
    sealed class SavedWindow { public List<SavedTab> tabs = new List<SavedTab>(); public int active; }
    sealed class SessionData { public bool clean = true; public List<SavedWindow> windows = new List<SavedWindow>(); }

    /// <summary>Open windows and tabs, saved a moment after each change so a crash loses almost nothing.</summary>
    static class Session
    {
        static JsonFile<SessionData> file;
        public static SessionData Previous { get; private set; }
        public static Func<List<SavedWindow>> Collect;

        public static void Load()
        {
            file = new JsonFile<SessionData>(AppPaths.File("session.json"), 1500);
            Previous = new SessionData { clean = file.Value.clean, windows = file.Value.windows };
            file.Value.clean = false;
            file.BeforeSave = () => { if (Collect != null) file.Value.windows = Collect(); };
        }
        public static void Changed() { if (Collect != null) file.Changed(); }
        public static void Save(bool clean) { file.Value.clean = clean; file.Flush(); }
    }
}
