# Holds the photo in the page in front over the tab called Letter, then lets go in the middle of the page. The pointer goes back to where it was.
param([int]$Id)
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @'
using System; using System.Runtime.InteropServices;
public class M { public struct P { public int x, y; } public struct R { public int l, t, r, b; }
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y); [DllImport("user32.dll")] public static extern bool GetCursorPos(out P p); [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e); [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h); [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r); [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c); [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(P p); [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int c, uint f); [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr h, uint f); }
'@
[void][M]::SetProcessDpiAwarenessContext([IntPtr](-4)); $A = [Windows.Automation.AutomationElement]
$h = (Get-Process -Id $Id).MainWindowHandle; $w = $A::FromHandle($h); $c = New-Object Windows.Automation.AndCondition (New-Object Windows.Automation.PropertyCondition ($A::NameProperty, 'Letter')), (New-Object Windows.Automation.PropertyCondition ($A::ControlTypeProperty, [Windows.Automation.ControlType]::TabItem))
$tab = $w.FindFirst('Descendants', $c); if (-not $tab) { 'the tab was not found'; exit }; $t = $tab.Current.BoundingRectangle; $r = New-Object M+R; [void][M]::GetWindowRect($h, [ref]$r)
$tx = [int]($t.Left + 40); $ty = [int]($t.Top + $t.Height / 2); $x = [int](($r.l + $r.r) / 2) + 120; $y = [int](($r.t + $r.b) / 2) + 60; $was = New-Object M+P; [void][M]::GetCursorPos([ref]$was)
[void][M]::SetWindowPos($h, [IntPtr](-1), 0, 0, 0, 0, 0x43); [void][M]::SetForegroundWindow($h); Start-Sleep -Milliseconds 300; $q = New-Object M+P; $q.x = $x; $q.y = $y; if ([M]::GetAncestor([M]::WindowFromPoint($q), 2) -ne $h) { 'something else is in front, so nothing was dragged'; exit }
function Go($x1, $y1, $x2, $y2, $n) { for ($i = 1; $i -le $n; $i++) { [void][M]::SetCursorPos([int]($x1 + ($x2 - $x1) * $i / $n), [int]($y1 + ($y2 - $y1) * $i / $n)); [M]::mouse_event(1, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 12 } }
try { [void][M]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 200; [M]::mouse_event(2, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 120; Go $x $y ($x + 30) ($y - 20) 10; Go ($x + 30) ($y - 20) $tx $ty 40; Start-Sleep -Milliseconds 1200; "in front after holding: $($tab.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Current.IsSelected)"; Go $tx $ty $x $y 40; Start-Sleep -Milliseconds 400 }
finally { [M]::mouse_event(4, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 300; [void][M]::SetCursorPos($was.x, $was.y) }
