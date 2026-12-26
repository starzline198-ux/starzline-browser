# Draws the Starzline mark and writes the .ico and .png files. The mark: a four-point star whose right ray runs on as a line.
Add-Type -AssemblyName PresentationCore, WindowsBase
$root = Split-Path $PSScriptRoot
$star = 'M 112 40 C 118 98 126 111 164 118 L 256 124 L 256 132 L 164 138 C 126 145 118 158 112 216 C 106 158 98 145 34 128 C 98 111 106 98 112 40 Z'
function Render([int]$s, [string]$tile, [string]$ink) {
  $v = New-Object Windows.Media.DrawingVisual; $d = $v.RenderOpen()
  $d.PushTransform((New-Object Windows.Media.ScaleTransform ($s/256), ($s/256)))
  $c = New-Object Windows.Media.BrushConverter
  $clip = New-Object Windows.Media.RectangleGeometry (New-Object Windows.Rect 8,8,240,240), 58, 58
  if ($tile) { $d.DrawGeometry($c.ConvertFrom($tile), $null, $clip) }
  $d.PushClip($clip)
  $geo = [Windows.Media.Geometry]::Parse($star)
  # small sizes need a heavier star to stay legible
  $pen = $null; if ($s -le 32) { $pen = New-Object Windows.Media.Pen $c.ConvertFrom($ink), (320/$s) }
  $d.DrawGeometry($c.ConvertFrom($ink), $pen, $geo); $d.Pop(); $d.Pop(); $d.Close()
  $b = New-Object Windows.Media.Imaging.RenderTargetBitmap $s,$s,96,96,([Windows.Media.PixelFormats]::Pbgra32); $b.Render($v)
  $e = New-Object Windows.Media.Imaging.PngBitmapEncoder; $e.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($b))
  $m = New-Object IO.MemoryStream; $e.Save($m); ,$m.ToArray()
}
function Write-Ico($path, $tile, $ink) {
  $sizes = 16,20,24,32,40,48,64,128,256; $imgs = @($sizes | ForEach-Object { ,(Render $_ $tile $ink) })
  $w = New-Object IO.BinaryWriter ([IO.File]::Create($path)); $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
  $off = 6 + 16*$sizes.Count
  for ($i=0; $i -lt $sizes.Count; $i++) { $b=[byte]($sizes[$i] % 256); $w.Write($b); $w.Write($b); $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$imgs[$i].Length); $w.Write([uint32]$off); $off += $imgs[$i].Length }
  $imgs | ForEach-Object { $w.Write([byte[]]$_) }; $w.Close()
}
Write-Ico "$root\src\Starzline\Assets\starzline.ico" '#1D2742' '#F2C85B'
Write-Ico "$root\src\Starzline\Assets\private.ico" '#2C2145' '#C9B6FF'
[IO.File]::WriteAllBytes("$root\src\Starzline\Assets\logo.png", (Render 256 '#1D2742' '#F2C85B'))
[IO.File]::WriteAllBytes("$root\installer\wizard-small.png", (Render 138 '#1D2742' '#F2C85B'))
"M0 0" | Out-Null
