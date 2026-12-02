# Generates assets/icon-on.ico (white, connected) and assets/icon-off.ico (grey, not connected).
# Each .ico holds several sizes (PNG-compressed) so Windows picks a sharp one at any DPI.
# Run with Windows PowerShell 5.1:  powershell -ExecutionPolicy Bypass -File tools\make-icons.ps1
Add-Type -AssemblyName System.Drawing
$ErrorActionPreference = 'Stop'
$assets = Join-Path (Split-Path $PSScriptRoot) 'assets'
New-Item -ItemType Directory -Force $assets | Out-Null

# Draws a pair of stem-style earbuds on a 32x32 design grid, scaled to $size.
function New-EarbudsPng([int]$size, [int]$value) {
    $bmp = New-Object System.Drawing.Bitmap $size, $size
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $s = $size / 32.0
    $g.ScaleTransform($s, $s)
    $draw = {
        param([float]$dx, [float]$dy, [System.Drawing.Color]$c, [bool]$mesh)
        $b = New-Object System.Drawing.SolidBrush $c
        $p = New-Object System.Drawing.Pen $c, 5
        $p.StartCap = 'Round'; $p.EndCap = 'Round'
        foreach ($left in $true, $false) {
            $x  = if ($left) { 2.5 } else { 17.5 }
            $xs = if ($left) { 11.5 } else { 20.5 }
            $g.FillEllipse($b, $x + $dx, 3 + $dy, 12, 11)
            $g.DrawLine($p, $xs + $dx, 10 + $dy, $xs + $dx, 26 + $dy)
            if ($mesh) {
                $m = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(140, 90, 90, 90))
                $xm = if ($left) { 5 } else { 23 }
                $g.FillEllipse($m, $xm, 6, 4, 4); $m.Dispose()
            }
        }
        $b.Dispose(); $p.Dispose()
    }
    & $draw 1.2 1.6 ([System.Drawing.Color]::FromArgb(115, 0, 0, 0)) $false      # soft shadow
    & $draw 0 0 ([System.Drawing.Color]::FromArgb(255, $value, $value, $value)) $true
    $g.Dispose()
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
    , $ms.ToArray()
}

function Write-Ico([string]$path, [int]$value) {
    $sizes = 16, 20, 24, 32, 40, 48, 64, 256
    $pngs = foreach ($sz in $sizes) { , (New-EarbudsPng $sz $value) }
    $fs = [System.IO.File]::Create($path); $w = New-Object System.IO.BinaryWriter $fs
    $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
    $offset = 6 + 16 * $sizes.Count
    for ($i = 0; $i -lt $sizes.Count; $i++) {
        $d = if ($sizes[$i] -ge 256) { 0 } else { $sizes[$i] }
        $w.Write([byte]$d); $w.Write([byte]$d); $w.Write([byte]0); $w.Write([byte]0)
        $w.Write([uint16]1); $w.Write([uint16]32)
        $w.Write([uint32]$pngs[$i].Length); $w.Write([uint32]$offset)
        $offset += $pngs[$i].Length
    }
    foreach ($p in $pngs) { $w.Write($p) }
    $w.Close()
    Write-Host "Written $path"
}

Write-Ico (Join-Path $assets 'icon-on.ico') 255
Write-Ico (Join-Path $assets 'icon-off.ico') 150

# README logo: white earbuds on a dark rounded square, readable on light and dark GitHub themes.
function Write-Logo([string]$path, [int]$size) {
    $bmp = New-Object System.Drawing.Bitmap $size, $size
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $r = [int]($size * 0.22); $d = 2 * $r
    $path2 = New-Object System.Drawing.Drawing2D.GraphicsPath
    $path2.AddArc(0, 0, $d, $d, 180, 90); $path2.AddArc($size - $d - 1, 0, $d, $d, 270, 90)
    $path2.AddArc($size - $d - 1, $size - $d - 1, $d, $d, 0, 90); $path2.AddArc(0, $size - $d - 1, $d, $d, 90, 90)
    $path2.CloseFigure()
    $bg = New-Object System.Drawing.Drawing2D.LinearGradientBrush (New-Object System.Drawing.Point 0, 0), (New-Object System.Drawing.Point 0, $size), ([System.Drawing.Color]::FromArgb(55, 65, 81)), ([System.Drawing.Color]::FromArgb(17, 24, 39))
    $g.FillPath($bg, $path2)
    $pad = [int]($size * 0.18)
    $inner = [System.Drawing.Image]::FromStream((New-Object System.IO.MemoryStream (, (New-EarbudsPng ($size - 2 * $pad) 255))))
    $g.DrawImage($inner, $pad, $pad + [int]($size * 0.03), $size - 2 * $pad, $size - 2 * $pad)
    $g.Dispose()
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
    Write-Host "Written $path"
}
Write-Logo (Join-Path $assets 'logo.png') 256
