# Drives the native half of Starzline through Windows UI Automation. Reads one JSON command per line, answers one JSON line.
param([int]$ProcessId)
[Console]::OutputEncoding = [Text.Encoding]::UTF8; $ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class U { [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h); [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow(); [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v); [DllImport("user32.dll")] public static extern int GetWindowThreadProcessId(IntPtr h, out int p); 
 [DllImport("user32.dll")] static extern bool AttachThreadInput(int a, int b, bool on); [DllImport("kernel32.dll")] static extern int GetCurrentThreadId(); [DllImport("user32.dll")] static extern bool SetKeyboardState(byte[] s); [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, int m, IntPtr w, IntPtr l); [DllImport("user32.dll")] static extern IntPtr SendMessageTimeout(IntPtr h, int m, IntPtr w, IntPtr l, int f, int t, out IntPtr r); [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(int t, ref GI i); [DllImport("user32.dll")] static extern uint MapVirtualKey(uint k, uint t);
 [StructLayout(LayoutKind.Sequential)] struct GI { public int cb, flags; public IntPtr active, focus, capture, menu, move, caret; public int l, t, r, b; }
 [StructLayout(LayoutKind.Sequential)] struct PT { public int x, y; } [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(PT p); [DllImport("user32.dll")] static extern bool ScreenToClient(IntPtr h, ref PT p);
 [DllImport("user32.dll")] static extern IntPtr GetCursor(); [DllImport("user32.dll")] static extern IntPtr LoadCursor(IntPtr h, IntPtr n); [DllImport("user32.dll", EntryPoint="SendMessageTimeoutW")] static extern IntPtr Ask(IntPtr h, int m, IntPtr w, IntPtr l, int f, int ms, out IntPtr r);
 // Which pointer the window under this place shows there.
 public static string Pointer(int x, int y) { var q = new PT { x = x, y = y }; var h = WindowFromPoint(q); ScreenToClient(h, ref q); int p, t = GetWindowThreadProcessId(h, out p), me = GetCurrentThreadId(); IntPtr r; AttachThreadInput(me, t, true); Ask(h, 0x200, IntPtr.Zero, (IntPtr)((q.y << 16) | (q.x & 0xFFFF)), 0, 2000, out r); var c = GetCursor(); AttachThreadInput(me, t, false); return c == LoadCursor(IntPtr.Zero, (IntPtr)32649) ? "finger" : c == LoadCursor(IntPtr.Zero, (IntPtr)32513) ? "text" : c == LoadCursor(IntPtr.Zero, (IntPtr)32512) ? "arrow" : "other"; }
 // The pages on the screen in a window: how far from its left edge each starts, and how wide it is.
 delegate bool Each(IntPtr h, IntPtr l); [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h, Each f, IntPtr l); [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h); [DllImport("user32.dll")] static extern IntPtr GetParent(IntPtr h); [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RC r); [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, System.Text.StringBuilder s, int n); [StructLayout(LayoutKind.Sequential)] struct RC { public int l, t, r, b; }
 public static string[] Pages(IntPtr top) { var o = new System.Collections.Generic.List<string>(); RC w; GetWindowRect(top, out w); EnumChildWindows(top, (h, l) => { var s = new System.Text.StringBuilder(99); GetClassName(h, s, 99); if (GetParent(h) == top && s.ToString().StartsWith("Chrome_WidgetWin") && IsWindowVisible(h)) { RC r; GetWindowRect(h, out r); o.Add((r.l - w.l) + "+" + (r.r - r.l)); } return true; }, IntPtr.Zero); o.Sort((a, b) => int.Parse(a.Split('+')[0]) - int.Parse(b.Split('+')[0])); return o.ToArray(); }
 public static void Push(IntPtr box, int button) { PostMessage(box, 0x111, (IntPtr)button, IntPtr.Zero); }
 // Moves from one place on the screen to another with the button down, or just points at it.
 public static void Drag(int x, int y, int x2, int y2, bool hover) { var a = new PT { x = x, y = y }; var h = WindowFromPoint(a); Func<int, int, IntPtr> at = (px, py) => { var q = new PT { x = px, y = py }; ScreenToClient(h, ref q); return (IntPtr)((q.y << 16) | (q.x & 0xFFFF)); }; PostMessage(h, 0x200, IntPtr.Zero, at(x, y)); if (hover) { var to = at(x, y); var t = new System.Threading.Thread(() => { for (int i = 0; i < 700; i++) { PostMessage(h, 0x200, IntPtr.Zero, to); System.Threading.Thread.Sleep(2); } }); t.IsBackground = true; t.Start(); return; } /* the real pointer is elsewhere, so Windows keeps saying it left */ PostMessage(h, 0x201, (IntPtr)1, at(x, y)); for (int i = 1; i <= 8; i++) { System.Threading.Thread.Sleep(15); PostMessage(h, 0x200, (IntPtr)1, at(x + (x2 - x) * i / 8, y + (y2 - y) * i / 8)); } System.Threading.Thread.Sleep(30); PostMessage(h, 0x202, IntPtr.Zero, at(x2, y2)); }
 // Takes hold of a place in a window and moves through others with the button down. Whichever window has hold of the pointer by then gets each step, as with a real mouse.
 public static void Haul(IntPtr h, int x, int y, int[] path, bool let_go) { int p, t = GetWindowThreadProcessId(h, out p); Func<IntPtr, int, int, IntPtr> at = (w, px, py) => { var q = new PT { x = px, y = py }; ScreenToClient(w, ref q); return (IntPtr)((q.y << 16) | (q.x & 0xFFFF)); }; Func<IntPtr> who = () => { var g = new GI(); g.cb = Marshal.SizeOf(g); GetGUIThreadInfo(t, ref g); return g.capture == IntPtr.Zero ? h : g.capture; }; IntPtr r;
   PostMessage(h, 0x200, IntPtr.Zero, at(h, x, y)); PostMessage(h, 0x201, (IntPtr)1, at(h, x, y)); System.Threading.Thread.Sleep(80); int cx = x, cy = y; for (int n = 0; n + 1 < path.Length; n += 2) { for (int i = 1; i <= 10; i++) { var w = who(); PostMessage(w, 0x200, (IntPtr)1, at(w, cx + (path[n] - cx) * i / 10, cy + (path[n + 1] - cy) * i / 10)); Ask(w, 0, IntPtr.Zero, IntPtr.Zero, 0, 3000, out r); System.Threading.Thread.Sleep(20); } cx = path[n]; cy = path[n + 1]; } if (let_go) { var w = who(); PostMessage(w, 0x202, IntPtr.Zero, at(w, cx, cy)); } }
 public static void Wheel(IntPtr h, int x, int y, int by) { PostMessage(WindowFromPoint(new PT { x = x, y = y }), 0x20A, (IntPtr)(by << 16), (IntPtr)((y << 16) | (x & 0xFFFF))); }
 public static void Right(IntPtr h, int x, int y) { var q = new PT { x = x, y = y }; ScreenToClient(h, ref q); var l = (IntPtr)((q.y << 16) | (q.x & 0xFFFF)); PostMessage(h, 0x204, (IntPtr)2, l); PostMessage(h, 0x205, IntPtr.Zero, l); }
 // A hidden desktop gets no hardware input, so set the key state on the threads involved and post the key to whatever has focus.
 public static string Press(IntPtr top, byte[] mods, byte key) {
   int p, t = GetWindowThreadProcessId(top, out p), me = GetCurrentThreadId(); var g = new GI(); g.cb = Marshal.SizeOf(g); GetGUIThreadInfo(t, ref g); var f = g.focus == IntPtr.Zero ? top : g.focus; int ft = GetWindowThreadProcessId(f, out p);
   AttachThreadInput(me, t, true); if (ft != t) AttachThreadInput(me, ft, true); var s = new byte[256]; foreach (var m in mods) { s[m] = 0x80; if (m == 0x11) s[0xA2] = 0x80; if (m == 0x10) s[0xA0] = 0x80; if (m == 0x12) s[0xA4] = 0x80; } SetKeyboardState(s); bool alt = Array.IndexOf(mods, (byte)0x12) >= 0; long l = 1L + ((long)MapVirtualKey(key, 0) << 16) + (key >= 0x21 && key <= 0x2E ? 1L << 24 : 0L) + (alt ? 1L << 29 : 0L); IntPtr r;
   PostMessage(f, alt ? 0x104 : 0x100, (IntPtr)key, (IntPtr)l); SendMessageTimeout(top, 0, IntPtr.Zero, IntPtr.Zero, 0, 2000, out r); System.Threading.Thread.Sleep(120); SendMessageTimeout(top, 0, IntPtr.Zero, IntPtr.Zero, 0, 2000, out r); PostMessage(f, alt ? 0x105 : 0x101, (IntPtr)key, (IntPtr)(l + 0xC0000000L)); System.Threading.Thread.Sleep(20); SetKeyboardState(new byte[256]); if (ft != t) AttachThreadInput(me, ft, false); AttachThreadInput(me, t, false); return "ok"; } }
'@
[U]::SetProcessDpiAwarenessContext([IntPtr](-4)) | Out-Null
$A=[Windows.Automation.AutomationElement]; $T=[Windows.Automation.TreeScope]; $C=[Windows.Automation.PropertyCondition]
function Tops { $A::RootElement.FindAll($T::Children, (New-Object $C $A::ProcessIdProperty, $ProcessId)) }
function Mains { Tops | Where-Object { $_.Current.Name -match 'Starzline' } }
# walks only our own controls, never into web content
function Find($name, $prop, [switch]$control) { $c = New-Object $C $prop, $name; foreach ($w in Tops) { $e = Dig $w $c $control; if ($e) { return $e } }; $null }
$walker = New-Object Windows.Automation.TreeWalker (New-Object Windows.Automation.PropertyCondition $A::FrameworkIdProperty, 'Starzline')
function Dig($e, $c, $control) { $n = $walker.GetFirstChild($e); while ($n) { try { if ($n.FindFirst($T::Element, $c) -and -not $n.Current.IsOffscreen -and (-not $control -or ($n.Current.ClassName -ne 'StarzlineTab' -and $n.Current.ControlType -ne [Windows.Automation.ControlType]::Text -and $n.Current.ControlType -ne [Windows.Automation.ControlType]::ToolTip))) { return $n }; $r = Dig $n $c $control; if ($r) { return $r } } catch {}; $n = $walker.GetNextSibling($n) }; $null }
function All($e, $out) { $n = $walker.GetFirstChild($e); while ($n) { try { $out.Add($n) | Out-Null; All $n $out } catch {}; $n = $walker.GetNextSibling($n) } }
# a control and the window it's in
function Held($m) { $c = New-Object $C $A::NameProperty, $m.name; foreach ($w in Tops) { $e = Dig $w $c $true; if (-not $e) { $e = Dig $w $c $false }; if ($e) { return @([IntPtr]$w.Current.NativeWindowHandle, $e.Current.BoundingRectangle) } }; throw "no control: $($m.name)" }
function Need($m) { for ($i=0; $i -lt 20; $i++) { $e = if ($m.id) { Find $m.id $A::AutomationIdProperty } else { Find $m.name $A::NameProperty }; if ($e) { return $e }; Start-Sleep -Milliseconds 100 }; throw "no control: $($m.id)$($m.name)" }
$vk=@{ctrl=0x11;shift=0x10;alt=0x12;tab=9;enter=13;esc=27;f11=0x7A;f5=0x74;left=0x25;right=0x27;del=0x2E;down=0x28;plus=0xBB;minus=0xBD;f2=0x71;home=0x24;end=0x23;up=0x26;back=8;menu=0x5D}
while ($null -ne ($line = [Console]::In.ReadLine())) {
  $r = @{ ok = $true }
  try { $m = $line | ConvertFrom-Json
    switch ($m.do) {
      'click' { $e = if ($m.name) { Find $m.name $A::NameProperty -control }; if (-not $e) { $e = Need $m }; $p=$null; if ($e.TryGetCurrentPattern([Windows.Automation.InvokePattern]::Pattern,[ref]$p)) { $p.Invoke() } elseif ($e.TryGetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern,[ref]$p)) { $p.Select() } elseif ($e.TryGetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern,[ref]$p)) { $p.Expand() } else { throw "not clickable: $($e.Current.ClassName) $($e.Current.ControlType.ProgrammaticName)" } }
      'drag' { $q = (Need $m).Current.BoundingRectangle; $z = if ($m.to) { (Need @{ name = $m.to }).Current.BoundingRectangle } else { $q }; $x = [int]($q.Left + 24); $y = [int]($q.Top + 14); if ($m.by) { [U]::Drag($x, $y, $x + $m.by[0], $y + $m.by[1], $false) } else { [U]::Drag($x, $y, [int]($z.Right - 24), [int]($z.Bottom - 14), [bool]$m.hover) } }
      'haul' { $h = Held $m; [U]::Haul($h[0], [int]($h[1].Left + $(if ($m.from) { $m.from } else { 40 })), [int]($h[1].Top + 24), [int[]]$m.path, $true) }
      'wheel' { $h = Held $m; [U]::Wheel($h[0], [int]($h[1].Left + 40), [int]($h[1].Top + 8), [int]$m.by) }
      'right' { $h = Held $m; [U]::Right($h[0], [int]($h[1].Left + 40), [int]($h[1].Top + 24)) }
      'where' { $q = (Held $m)[1]; $r.v = @{ x = [int]$q.Left; y = [int]$q.Top; w = [int]$q.Width; h = [int]$q.Height } }
      'layout' { $r.v = @(Mains | ForEach-Object { $l = New-Object Collections.ArrayList; All $_ $l; $q = $_.Current.BoundingRectangle; @{ name = $_.Current.Name; x = [int]$q.Left; y = [int]$q.Top; w = [int]$q.Width; h = [int]$q.Height; tabs = @($l | Where-Object { $_.Current.ClassName -eq 'StarzlineTab' } | ForEach-Object { $_.Current.Name }) } }) }
      'pointer' { $q = (Need $m).Current.BoundingRectangle; $r.v = [U]::Pointer([int](($q.Left + $q.Right) / 2), [int](($q.Top + $q.Bottom) / 2)) }
      'has' { $r.v = [bool](Find $m.name $A::NameProperty) }
      'enabled' { $r.v = (Need $m).Current.IsEnabled }
      'left' { $r.v = [int]$(if ($m.control) { Find $m.name $A::NameProperty -control } else { Need $m }).Current.BoundingRectangle.Left }
      'value' { $r.v = (Need $m).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).Current.Value }
      'set' { $e = Need $m; if (-not $m.panel) { [U]::SetForegroundWindow([IntPtr](Mains | Select-Object -First 1).Current.NativeWindowHandle) | Out-Null }; $e.SetFocus(); $e.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($m.text) }
      'tabs' { $l = New-Object Collections.ArrayList; foreach ($w in Tops) { All $w $l }; $r.v = @($l | Where-Object { $_.Current.ClassName -eq 'StarzlineTab' } | ForEach-Object { @{ name=$_.Current.Name; state=$_.Current.ItemStatus; on=$_.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Current.IsSelected } }) }
      'names' { $l = New-Object Collections.ArrayList; foreach ($w in Tops) { All $w $l }; $r.v = @($l | ForEach-Object { $_.Current.Name } | Where-Object { $_ }) }
      # a plain Windows message box: what it says, and pressing one of its buttons by number (6 Yes, 7 No, and 2 for a box with only OK)
      'box' { $r.v = [string](Tops | Where-Object { $_.Current.ClassName -eq '#32770' } | ForEach-Object { $_.FindFirst($T::Children, (New-Object $C $A::AutomationIdProperty, '65535')).Current.Name } | Select-Object -First 1) }
      'answer' { $d = Tops | Where-Object { $_.Current.ClassName -eq '#32770' } | Select-Object -First 1; [U]::Push([IntPtr]$d.Current.NativeWindowHandle, [int]$m.button) }
      'pages' { $r.v = [U]::Pages([IntPtr](Mains | Select-Object -First 1).Current.NativeWindowHandle) }
      'windows' { $r.v = @(Mains | ForEach-Object { $_.Current.Name }) }
      'keys' { $h = [IntPtr](Mains | Where-Object { -not $m.window -or $_.Current.Name -match $m.window } | Select-Object -First 1).Current.NativeWindowHandle; [U]::SetForegroundWindow($h) | Out-Null; Start-Sleep -Milliseconds 60
        $ks = @($m.keys.ToLower().Split('+') | ForEach-Object { if ($vk[$_]) { [byte]$vk[$_] } else { [byte][char]$_.ToUpper() } }); $mods = [byte[]]@($ks | Select-Object -SkipLast 1); if ($ks.Count -eq 1) { $mods = [byte[]]@() }; [U]::Press($h, $mods, $ks[-1]) | Out-Null }
      # a window Windows itself put up about files, like the one that asks whether to replace something
      'asked' { $r.v = [bool](Tops | Where-Object { $_.Current.ClassName -eq 'OperationStatusWindow' }) }
      'dismiss' { (Tops | Where-Object { $_.Current.ClassName -eq 'OperationStatusWindow' } | Select-Object -First 1).GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern).Close() }
      'close' { foreach ($w in Mains) { if (-not $m.window -or $w.Current.Name -match $m.window) { $w.GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern).Close(); break } } }
      default { throw 'unknown' } } }
  catch { $r = @{ ok = $false; error = "$($_.Exception.Message)" } }
  [Console]::Out.WriteLine(($r | ConvertTo-Json -Compress -Depth 4))
}
