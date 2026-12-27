# Draws the Starzline Files icon: a folder with the Starzline mark on it, its ray running off the right edge.
Add-Type -AssemblyName PresentationCore, WindowsBase
$root = Split-Path $PSScriptRoot; $c = New-Object Windows.Media.BrushConverter
$folder = 'M 28 60 C 28 48 37 40 48 40 L 98 40 C 106 40 111 43 116 49 L 126 62 L 208 62 C 220 62 228 71 228 82 L 228 196 C 228 208 220 216 208 216 L 48 216 C 37 216 28 208 28 196 Z'
$star = 'M 112 84 C 116 121 122 131 147 136 L 228 140 L 228 146 L 147 150 C 122 155 116 165 112 202 C 108 165 102 155 58 143 C 102 131 108 121 112 84 Z'
function Render([int]$s) {
  $v = New-Object Windows.Media.DrawingVisual; $d = $v.RenderOpen(); $d.PushTransform((New-Object Windows.Media.ScaleTransform ($s/256), ($s/256)))
  $d.DrawGeometry($c.ConvertFrom('#F2C85B'), $null, [Windows.Media.Geometry]::Parse($folder)); $pen = $null; if ($s -le 32) { $pen = New-Object Windows.Media.Pen $c.ConvertFrom('#1D2742'), (220/$s) }
  $d.PushClip([Windows.Media.Geometry]::Parse($folder)); $d.DrawGeometry($c.ConvertFrom('#1D2742'), $pen, [Windows.Media.Geometry]::Parse($star)); $d.Pop(); $d.Pop(); $d.Close()
  $b = New-Object Windows.Media.Imaging.RenderTargetBitmap $s,$s,96,96,([Windows.Media.PixelFormats]::Pbgra32); $b.Render($v); $e = New-Object Windows.Media.Imaging.PngBitmapEncoder; $e.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($b)); $m = New-Object IO.MemoryStream; $e.Save($m); ,$m.ToArray()
}
$sizes = 16,20,24,32,40,48,64,128,256; $imgs = @($sizes | ForEach-Object { ,(Render $_) }); $w = New-Object IO.BinaryWriter ([IO.File]::Create("$root\src\files\files.ico")); $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count); $off = 6 + 16*$sizes.Count
for ($i=0; $i -lt $sizes.Count; $i++) { $b=[byte]($sizes[$i] % 256); $w.Write($b); $w.Write($b); $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$imgs[$i].Length); $w.Write([uint32]$off); $off += $imgs[$i].Length }
$imgs | ForEach-Object { $w.Write([byte[]]$_) }; $w.Close()
