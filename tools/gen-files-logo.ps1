# Draws the Starzline Files icon: a navy folder with a gold tab, and the Starzline mark in gold with its line running off the right edge.
Add-Type -AssemblyName PresentationCore, WindowsBase
$root = Split-Path $PSScriptRoot; $c = New-Object Windows.Media.BrushConverter; $gold = $c.ConvertFrom('#F2C85B')
$back = [Windows.Media.Geometry]::Parse('M 12 60 C 12 43 23 33 39 33 L 92 33 C 102 33 108 36 114 44 L 127 59 L 216 59 C 233 59 244 70 244 87 L 244 190 L 12 190 Z')
$front = [Windows.Media.Geometry]::Parse('M 12 101 C 12 88 22 80 34 80 L 222 80 C 234 80 244 88 244 101 L 244 197 C 244 213 233 224 217 224 L 39 224 C 23 224 12 213 12 197 Z')
$star = [Windows.Media.Geometry]::Parse('M 102 94 C 106 131 112 140 137 145 L 244 149 L 244 156 L 137 160 C 112 165 106 174 102 211 C 98 174 92 165 55 152.5 C 92 140 98 131 102 94 Z')
$face = New-Object Windows.Media.LinearGradientBrush ([Windows.Media.ColorConverter]::ConvertFromString('#27345A')), ([Windows.Media.ColorConverter]::ConvertFromString('#1A2340')), 90
function Render([int]$s) {
  $v = New-Object Windows.Media.DrawingVisual; $d = $v.RenderOpen(); $d.PushTransform((New-Object Windows.Media.ScaleTransform ($s/256), ($s/256))); $d.DrawGeometry($c.ConvertFrom('#D9A53A'), $null, $back); $d.DrawGeometry($face, $null, $front)
  # small sizes need a heavier star to stay legible
  $pen = $null; if ($s -le 48) { $pen = New-Object Windows.Media.Pen $gold, (220/$s) }; $d.PushClip($front); $d.DrawGeometry($gold, $pen, $star); $d.Pop(); $d.Pop(); $d.Close()
  $b = New-Object Windows.Media.Imaging.RenderTargetBitmap $s,$s,96,96,([Windows.Media.PixelFormats]::Pbgra32); $b.Render($v); $e = New-Object Windows.Media.Imaging.PngBitmapEncoder; $e.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($b)); $m = New-Object IO.MemoryStream; $e.Save($m); ,$m.ToArray()
}
$sizes = 16,20,24,32,40,48,64,128,256; $imgs = @($sizes | ForEach-Object { ,(Render $_) }); $w = New-Object IO.BinaryWriter ([IO.File]::Create("$root\src\files\files.ico")); $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count); $off = 6 + 16*$sizes.Count
for ($i=0; $i -lt $sizes.Count; $i++) { $b=[byte]($sizes[$i] % 256); $w.Write($b); $w.Write($b); $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$imgs[$i].Length); $w.Write([uint32]$off); $off += $imgs[$i].Length }
$imgs | ForEach-Object { $w.Write([byte[]]$_) }; $w.Close()
