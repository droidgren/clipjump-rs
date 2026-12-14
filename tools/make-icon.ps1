# Generates res\clipjump-rs.ico (and later variants) with System.Drawing.
# Usage: powershell -ExecutionPolicy Bypass -File tools\make-icon.ps1 [-Variant normal|disabled|incognito] [-Out path]
#
# Design: a rounded square with a white clipboard on it, a stack of lines
# (the clips) and a small "jump" chevron. Drawn on a 256-unit grid and
# rendered separately at each size. Every size is stored PNG-compressed, which
# Windows (Vista and later) loads at any size and which keeps the exe small.

param(
    [ValidateSet('normal', 'disabled', 'incognito')]
    [string]$Variant = 'normal',
    [string]$Out,
    # Store sizes below 256 as uncompressed 32-bit DIBs instead of PNG
    # (about 40 KB larger; only for very old consumers of .ico files).
    [switch]$Dib
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

if (-not $Out) {
    $name = if ($Variant -eq 'normal') { 'clipjump-rs.ico' } else { "clipjump-rs-$Variant.ico" }
    $Out = Join-Path (Split-Path $PSScriptRoot -Parent) "res\$name"
}

switch ($Variant) {
    'normal'    { $bgTop = '#14B8A6'; $bgBottom = '#0F766E'; $accent = '#F59E0B' }
    'disabled'  { $bgTop = '#9CA3AF'; $bgBottom = '#4B5563'; $accent = '#E5E7EB' }
    'incognito' { $bgTop = '#6366F1'; $bgBottom = '#3730A3'; $accent = '#F59E0B' }
}

function Color($hex) { [System.Drawing.ColorTranslator]::FromHtml($hex) }

function New-RoundRect([single]$x, [single]$y, [single]$w, [single]$h, [single]$r) {
    $p = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = 2 * $r
    $p.AddArc($x, $y, $d, $d, 180, 90)
    $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    $p
}

function Render([int]$size) {
    $bmp = New-Object System.Drawing.Bitmap($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.PixelOffsetMode = 'HighQuality'
    $g.Clear([System.Drawing.Color]::Transparent)
    $s = $size / 256.0
    $g.ScaleTransform($s, $s)
    $small = $size -le 24

    # Background tile.
    $bg = New-RoundRect 8 8 240 240 48
    $brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
        (New-Object System.Drawing.PointF(0, 8)), (New-Object System.Drawing.PointF(0, 248)),
        (Color $bgTop), (Color $bgBottom))
    $g.FillPath($brush, $bg)

    # Clipboard board.
    $white = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::White)
    $board = if ($small) { New-RoundRect 52 44 152 180 20 } else { New-RoundRect 60 52 136 168 18 }
    $g.FillPath($white, $board)

    # Clip at the top of the board.
    $clipBrush = New-Object System.Drawing.SolidBrush((Color $bgBottom))
    $clip = if ($small) { New-RoundRect 92 28 72 40 12 } else { New-RoundRect 98 36 60 34 10 }
    $g.FillPath($clipBrush, $clip)

    # Stack of clips: lines on the board. Fewer, thicker lines at small sizes.
    $lineBrush = New-Object System.Drawing.SolidBrush((Color $bgBottom))
    if ($small) {
        $g.FillPath($lineBrush, (New-RoundRect 76 96 104 24 8))
        $g.FillPath($lineBrush, (New-RoundRect 76 140 72 24 8))
    } else {
        $g.FillPath($lineBrush, (New-RoundRect 82 96 92 16 6))
        $g.FillPath($lineBrush, (New-RoundRect 82 126 92 16 6))
        $g.FillPath($lineBrush, (New-RoundRect 82 156 56 16 6))
    }

    # Jump chevron in the bottom-right corner, on an accent disc.
    $accentBrush = New-Object System.Drawing.SolidBrush((Color $accent))
    if ($small) {
        $g.FillEllipse($accentBrush, 140, 140, 104, 104)
    } else {
        $g.FillEllipse($accentBrush, 150, 150, 92, 92)
    }
    $pen = New-Object System.Drawing.Pen([System.Drawing.Color]::White, $(if ($small) { 22 } else { 16 }))
    $pen.StartCap = 'Round'; $pen.EndCap = 'Round'; $pen.LineJoin = 'Round'
    if ($small) {
        $g.DrawLines($pen, [System.Drawing.PointF[]]@(
            (New-Object System.Drawing.PointF(166, 206)),
            (New-Object System.Drawing.PointF(192, 178)),
            (New-Object System.Drawing.PointF(218, 206))))
    } else {
        $g.DrawLines($pen, [System.Drawing.PointF[]]@(
            (New-Object System.Drawing.PointF(174, 208)),
            (New-Object System.Drawing.PointF(196, 184)),
            (New-Object System.Drawing.PointF(218, 208))))
    }

    $g.Dispose()
    $bmp
}

# 32-bit DIB icon image: BITMAPINFOHEADER (height doubled), bottom-up BGRA rows,
# then a 1-bit AND mask that is all zeros (the alpha channel does the work).
function To-Dib([System.Drawing.Bitmap]$bmp) {
    $w = $bmp.Width; $h = $bmp.Height
    $ms = New-Object System.IO.MemoryStream
    $bw = New-Object System.IO.BinaryWriter($ms)
    $bw.Write([int32]40); $bw.Write([int32]$w); $bw.Write([int32]($h * 2))
    $bw.Write([int16]1); $bw.Write([int16]32); $bw.Write([int32]0)
    $bw.Write([int32]0); $bw.Write([int32]0); $bw.Write([int32]0)
    $bw.Write([int32]0); $bw.Write([int32]0)
    $rect = New-Object System.Drawing.Rectangle(0, 0, $w, $h)
    $data = $bmp.LockBits($rect, 'ReadOnly', [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $row = New-Object byte[] ($w * 4)
    for ($y = $h - 1; $y -ge 0; $y--) {
        [System.Runtime.InteropServices.Marshal]::Copy([IntPtr]($data.Scan0.ToInt64() + $y * $data.Stride), $row, 0, $w * 4)
        $bw.Write($row)
    }
    $bmp.UnlockBits($data)
    $maskStride = [int]([math]::Ceiling($w / 32.0) * 4)
    $bw.Write((New-Object byte[] ($maskStride * $h)))
    $bw.Flush()
    $ms.ToArray()
}

function To-Png([System.Drawing.Bitmap]$bmp) {
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    $ms.ToArray()
}

$sizes = 16, 20, 24, 32, 40, 48, 64, 256
$images = foreach ($sz in $sizes) {
    $bmp = Render $sz
    $bytes = if ($sz -ge 256 -or -not $Dib) { To-Png $bmp } else { To-Dib $bmp }
    $bmp.Dispose()
    , $bytes
}

$ms = New-Object System.IO.MemoryStream
$bw = New-Object System.IO.BinaryWriter($ms)
$bw.Write([int16]0); $bw.Write([int16]1); $bw.Write([int16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $sz = $sizes[$i]
    $dim = if ($sz -ge 256) { 0 } else { $sz }
    $bw.Write([byte]$dim); $bw.Write([byte]$dim); $bw.Write([byte]0); $bw.Write([byte]0)
    $bw.Write([int16]1); $bw.Write([int16]32)
    $bw.Write([int32]$images[$i].Length); $bw.Write([int32]$offset)
    $offset += $images[$i].Length
}
foreach ($img in $images) { $bw.Write([byte[]]$img) }
$bw.Flush()

New-Item -ItemType Directory -Force (Split-Path $Out -Parent) | Out-Null
[System.IO.File]::WriteAllBytes($Out, $ms.ToArray())

# Preview PNG for review (not embedded).
$preview = Render 256
$preview.Save([System.IO.Path]::ChangeExtension($Out, '.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$preview.Dispose()
"Wrote $Out"
