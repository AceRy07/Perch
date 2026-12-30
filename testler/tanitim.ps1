# README resimlerini testlerin cizdigi goruntulerden yapar. Ornek veriler
# kullanilir, ekrandan hicbir sey alinmaz.
$kok = Split-Path $PSScriptRoot; Set-Location $kok; Add-Type -AssemblyName System.Drawing
function Resim($cikti, $w, $h, $parcalar) {
  $b = New-Object Drawing.Bitmap $w, $h; $g = [Drawing.Graphics]::FromImage($b)
  $g.Clear([Drawing.Color]::FromArgb(200, 200, 200)); $g.InterpolationMode = 'HighQualityBicubic'
  foreach ($p in $parcalar) {
    $s = [Drawing.Bitmap]::FromFile("$kok\target\goruntu\$($p[0]).bmp")
    $g.DrawImage($s, [Drawing.Rectangle]::new($p[1], $p[2], $p[3], $p[4]), [Drawing.Rectangle]::new($p[5], 0, $p[6], $p[7]), 'Pixel'); $s.Dispose()
  }
  $g.Dispose(); $b.Save("$kok\docs\$cikti"); $b.Dispose()
}
foreach ($dil in 'en', 'tr') {
  $env:PERCH_DIL = $dil; cmd /c "cargo test renders_every_mode 2>&1" | Select-String 'test result'
  $ek = if ($dil -eq 'tr') { '-tr' } else { '' }
  Resim "panel$ek.png" 1600 840 @(, @('3-panel', 0, 0, 1600, 840, 0, 1600, 840))
  foreach ($r in @(@('features', '51-ozellikler'), @('phone', '40-telefon'), @('discord', '49-discord-ses'), @('focus', '24-odak'), @('tools', '21-araclar'), @('shortcuts', '56-kisayollar'), @('claude', '57-claude'))) {
    Resim "$($r[0])$ek.png" 1600 840 @(, @($r[1], 0, 0, 1600, 840, 0, 1600, 840))
  }
  if ($dil -eq 'en') {
    Resim 'strip.png' 1100 100 @(, @('2-serit', 0, 0, 1100, 100, 250, 1100, 100))
    Resim 'looks.png' 1610 1270 @(@('17-render', 0, 0, 800, 420, 0, 1600, 840), @('14-duvar', 810, 0, 800, 420, 0, 1600, 840), @('13-acik', 0, 425, 800, 420, 0, 1600, 840), @('8-ara', 810, 425, 800, 420, 0, 1600, 840), @('9-sure', 0, 850, 800, 420, 0, 1600, 840), @('12-tema', 810, 850, 800, 420, 0, 1600, 840))
  }
}
