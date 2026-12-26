using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows.Input;
using Starzline.UI;

namespace Starzline.Core
{
    /// <summary>Everything the keyboard can do, with the default shortcut for each. People can change them in Settings.</summary>
    static class Commands
    {
        public static readonly (string id, string name, string keys)[] All =
        {
            ("newTab", "New tab", "Ctrl+T"),
            ("closeTab", "Close tab", "Ctrl+W"),
            ("reopenTab", "Reopen closed tab", "Ctrl+Shift+T"),
            ("newWindow", "New window", "Ctrl+N"),
            ("newPrivate", "New private window", "Ctrl+Shift+N"),
            ("nextTab", "Next tab", "Ctrl+Tab"),
            ("prevTab", "Previous tab", "Ctrl+Shift+Tab"),
            ("searchTabs", "Search open tabs", "Ctrl+Shift+A"),
            ("focusAddress", "Go to the address bar", "Ctrl+L"),
            ("reload", "Reload", "Ctrl+R"),
            ("hardReload", "Reload without cache", "Ctrl+Shift+R"),
            ("back", "Back", "Alt+Left"),
            ("forward", "Forward", "Alt+Right"),
            ("home", "Home", "Alt+Home"),
            ("bookmark", "Bookmark this page", "Ctrl+D"),
            ("bookmarks", "Bookmarks", "Ctrl+Shift+O"),
            ("bookmarkBar", "Show or hide the bookmarks bar", "Ctrl+Shift+B"),
            ("history", "History", "Ctrl+H"),
            ("downloads", "Downloads", "Ctrl+J"),
            ("memory", "Memory manager", "Shift+Escape"),
            ("suspendOthers", "Suspend all background tabs", "Ctrl+Shift+S"),
            ("assistant", "Open Orb, the assistant", "Ctrl+Shift+Space"),
            ("clearData", "Clear browsing data", "Ctrl+Shift+Delete"),
            ("fullscreen", "Full screen", "F11"),
        };
        // fixed extras that everyone's fingers already know
        static readonly Dictionary<string, string> Extra = new Dictionary<string, string>
        {
            ["F5"] = "reload", ["Ctrl+F5"] = "hardReload", ["Alt+D"] = "focusAddress", ["F6"] = "focusAddress", ["Ctrl+K"] = "focusAddress",
            ["Ctrl+F4"] = "closeTab", ["Ctrl+PageDown"] = "nextTab", ["Ctrl+PageUp"] = "prevTab", ["Escape"] = "stop", ["Ctrl+Shift+W"] = "closeWindow",
        };
        static Dictionary<string, string> map;

        static Commands() { Settings.Changed += k => { if (k == "keys") map = null; }; }

        public static string KeysFor(string id) => Settings.Current.keys.TryGetValue(id, out var k) ? k : All.FirstOrDefault(c => c.id == id).keys;

        static Dictionary<string, string> Map()
        {
            if (map != null) return map;
            var m = new Dictionary<string, string>(Extra);
            for (var i = 1; i <= 8; i++) m["Ctrl+" + i] = "tab" + i;
            m["Ctrl+9"] = "tabLast";
            foreach (var c in All) { var k = KeysFor(c.id); if (!string.IsNullOrEmpty(k)) m[k] = c.id; }
            return map = m;
        }

        public static string Describe(Key key)
        {
            var s = "";
            if (Native.Down(0x11)) s += "Ctrl+";
            if (Native.Down(0x12)) s += "Alt+";
            if (Native.Down(0x10)) s += "Shift+";
            string n;
            if (key >= Key.D0 && key <= Key.D9) n = ((int)(key - Key.D0)).ToString();
            else if (key >= Key.NumPad0 && key <= Key.NumPad9) n = ((int)(key - Key.NumPad0)).ToString();
            else if (key == Key.Next) n = "PageDown"; else if (key == Key.Prior) n = "PageUp";
            else n = key.ToString();
            return s + n;
        }

        public static string Match(Key key) => Map().TryGetValue(Describe(key), out var c) ? c : null;
        /// <summary>Named "Match" for the settings page: which command, if any, already uses these keys.</summary>
        public static string Owner(string keys) => Map().TryGetValue(keys, out var c) ? c : null;
    }
}
