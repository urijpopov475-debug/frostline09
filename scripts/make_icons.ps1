# Генерация PWA-иконок FROSTLINE 09 без внешних ассетов.
# Запуск: powershell -ExecutionPolicy Bypass -File scripts\make_icons.ps1
Add-Type -AssemblyName System.Drawing

$root = Split-Path -Parent $PSScriptRoot
$web = Join-Path $root "web"
$fontPath = Join-Path $root "assets\fonts\RussoOne-Regular.ttf"

$pfc = New-Object System.Drawing.Text.PrivateFontCollection
$pfc.AddFontFile($fontPath)
$family = $pfc.Families[0]

function Col([string]$hex, [int]$a = 255) {
    $r = [Convert]::ToInt32($hex.Substring(0, 2), 16)
    $g = [Convert]::ToInt32($hex.Substring(2, 2), 16)
    $b = [Convert]::ToInt32($hex.Substring(4, 2), 16)
    return [System.Drawing.Color]::FromArgb($a, $r, $g, $b)
}

$BG    = Col "050608"
$STEEL = Col "111419"
$FRAME = Col "2C3540"
$BRASS = Col "E29A3B"
$FROST = Col "52A5B8"
$SNOW  = Col "E8F2F5"
$INK   = Col "05080B"

function New-Brush($c) { New-Object System.Drawing.SolidBrush $c }

function Draw-Tracked($g, [string]$text, $font, $brush, [single]$cx, [single]$y, [single]$tracking) {
    $fmt = [System.Drawing.StringFormat]::GenericTypographic.Clone()
    $fmt.FormatFlags = $fmt.FormatFlags -bor [System.Drawing.StringFormatFlags]::MeasureTrailingSpaces
    $widths = @()
    $total = 0.0
    foreach ($ch in $text.ToCharArray()) {
        $w = $g.MeasureString([string]$ch, $font, 2000, $fmt).Width
        $widths += $w
        $total += $w
    }
    $total += $tracking * ($text.Length - 1)
    $x = $cx - $total / 2.0
    for ($i = 0; $i -lt $text.Length; $i++) {
        $g.DrawString([string]$text[$i], $font, $brush, $x, $y, $fmt)
        $x += $widths[$i] + $tracking
    }
    $fmt.Dispose()
    return $total
}

function New-Icon([int]$size, [string]$path) {
    $S = 512.0
    $bmp = New-Object System.Drawing.Bitmap([int]$S, [int]$S, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::None
    $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAlias
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g.Clear($BG)

    $bFrame = New-Brush $FRAME
    $bSteel = New-Brush $STEEL
    $bBrass = New-Brush $BRASS
    $bFrost = New-Brush $FROST
    $bSnow  = New-Brush $SNOW
    $bInk   = New-Brush $INK

    # Внутренняя стальная пластина и рамка 1px (в масштабе 512 — 2px).
    $g.FillRectangle($bSteel, 44, 44, 424, 424)
    $penFrame = New-Object System.Drawing.Pen($FRAME, 2.0)
    $g.DrawRectangle($penFrame, 44, 44, 424, 424)
    $penFrame.Dispose()

    # Угловые засечки: латунь + морозный акцент.
    $inset = 44.0
    $tick = 38.0
    $th = 5.0
    $far = 468.0
    #左上 / 右下 — латунь, 右上 / 左下 — мороз.
    $g.FillRectangle($bBrass, $inset - $th / 2, $inset - $th / 2, $tick, $th)
    $g.FillRectangle($bBrass, $inset - $th / 2, $inset - $th / 2, $th, $tick)
    $g.FillRectangle($bBrass, $far - $tick + $th / 2, $far - $th / 2, $tick, $th)
    $g.FillRectangle($bBrass, $far - $th / 2, $far - $tick + $th / 2, $th, $tick)
    $g.FillRectangle($bFrost, $far - $tick + $th / 2, $inset - $th / 2, $tick, $th)
    $g.FillRectangle($bFrost, $far - $th / 2, $inset - $th / 2, $th, $tick)
    $g.FillRectangle($bFrost, $inset - $th / 2, $far - $th / 2, $tick, $th)
    $g.FillRectangle($bFrost, $inset - $th / 2, $far - $tick + $th / 2, $th, $tick)

    # Фоновая дуга северного сияния (плоские полосы, без градиентов).
    $penAur1 = New-Object System.Drawing.Pen((Col "52A5B8" 46), 3.0)
    $penAur2 = New-Object System.Drawing.Pen((Col "52A5B8" 28), 7.0)
    $g.DrawArc($penAur2, 86, 196, 340, 340, 198, 144)
    $g.DrawArc($penAur1, 118, 228, 276, 276, 202, 136)
    $penAur1.Dispose(); $penAur2.Dispose()

    # Верхняя строка.
    $fBrand = New-Object System.Drawing.Font($family, 34.0, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
    Draw-Tracked $g "FROSTLINE" $fBrand $bBrass 256.0 92.0 7.0 | Out-Null
    $fBrand.Dispose()

    # Линия под брендом: сталь + латунная засечка по центру.
    $g.FillRectangle($bFrame, 136, 140, 240, 2)
    $g.FillRectangle($bBrass, 236, 138, 40, 6)

    # Главный номер "09".
    $fNum = New-Object System.Drawing.Font($family, 236.0, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
    $fmt = [System.Drawing.StringFormat]::GenericTypographic
    $num = "09"
    $m = $g.MeasureString($num, $fNum, 2000, $fmt)
    $nx = 256.0 - $m.Width / 2.0
    $ny = 168.0 - $m.Height * 0.16
    # Тень-подложка на 5 px вниз и вправо.
    $bShadow = New-Brush (Col "020304")
    $g.DrawString($num, $fNum, $bShadow, $nx + 5, $ny + 6, $fmt)
    $bShadow.Dispose()
    $g.DrawString($num, $fNum, $bSnow, $nx, $ny, $fmt)
    $fNum.Dispose()

    # Морозная полоса-подчёркивание под номером.
    $g.FillRectangle($bFrost, 116, 352, 280, 4)
    $g.FillRectangle($bBrass, 116, 352, 46, 4)

    # Мини-состав из четырёх вагонов на рельсе.
    $railY = 424.0
    $g.FillRectangle($bFrame, 92, $railY, 328, 2)
    for ($tx = 100; $tx -lt 420; $tx += 26) {
        $g.FillRectangle($bFrame, $tx, $railY - 4, 3, 4)
    }
    $carW = 44.0; $carH = 18.0; $gap = 5.0
    $trainW = $carW * 4 + $gap * 3
    $tx0 = 256.0 - $trainW / 2.0
    $ty = $railY - $carH - 4
    for ($i = 0; $i -lt 4; $i++) {
        $cx = $tx0 + $i * ($carW + $gap)
        $bCar = if ($i -eq 0 -or $i -eq 2) { $bSteel } else { $bFrost }
        $g.FillRectangle($bCar, [single]$cx, [single]$ty, [single]$carW, [single]$carH)
        $penCar = New-Object System.Drawing.Pen($FRAME, 2.0)
        $g.DrawRectangle($penCar, [single]$cx, [single]$ty, [single]$carW, [single]$carH)
        $penCar.Dispose()
        # Светящиеся окна.
        $winCol = if ($i -eq 0) { $bBrass } else { $bBrass }
        for ($w = 0; $w -lt 3; $w++) {
            $wx = $cx + 6 + $w * 12
            $g.FillRectangle($winCol, [single]$wx, [single]($ty + 5), 7, 6)
        }
        # Колёса.
        $g.FillRectangle($bInk, [single]($cx + 6), [single]($railY - 4), 8, 4)
        $g.FillRectangle($bInk, [single]($cx + $carW - 14), [single]($railY - 4), 8, 4)
    }
    # Локомотив: труба и фара.
    $g.FillRectangle($bSteel, [single]($tx0 + 6), [single]($ty - 5), 6, 5)
    $g.FillRectangle($bBrass, [single]($tx0 + 4), [single]($ty - 7), 10, 3)

    # Нижняя подпись.
    $fSub = New-Object System.Drawing.Font($family, 23.0, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
    Draw-Tracked $g "LAST EXPRESS" $fSub $bFrost 256.0 442.0 6.0 | Out-Null
    $fSub.Dispose()

    $g.Dispose()
    $bFrame.Dispose(); $bSteel.Dispose(); $bBrass.Dispose(); $bFrost.Dispose(); $bSnow.Dispose(); $bInk.Dispose()

    if ($size -ne 512) {
        $dst = New-Object System.Drawing.Bitmap($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
        $gd = [System.Drawing.Graphics]::FromImage($dst)
        $gd.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $gd.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
        $gd.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
        $ia = New-Object System.Drawing.Imaging.ImageAttributes
        $ia.SetWrapMode([System.Drawing.Drawing2D.WrapMode]::TileFlipXY)
        $gd.DrawImage($bmp, (New-Object System.Drawing.Rectangle(0, 0, $size, $size)), 0, 0, 512, 512, [System.Drawing.GraphicsUnit]::Pixel, $ia)
        $ia.Dispose(); $gd.Dispose()
        $dst.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
        $dst.Dispose()
    } else {
        $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    }
    $bmp.Dispose()
    Write-Host "[icon] $path (${size}x${size})"
}

New-Icon 512 (Join-Path $web "icon-512.png")
New-Icon 192 (Join-Path $web "icon-192.png")
New-Icon 180 (Join-Path $web "apple-touch-icon.png")
