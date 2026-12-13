# Bardwidth v0.14.0
# Reproducible Store marks in the project's engineering palette.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Destination)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'Store raster assets are rendered with Windows drawing APIs.' }
Add-Type -AssemblyName System.Drawing
New-Item -ItemType Directory -Path $Destination -ErrorAction Stop | Out-Null
$sizes = @{
    'Square44x44Logo.png' = 44
    'Square150x150Logo.png' = 150
    'StoreLogo.png' = 50
}
foreach ($entry in $sizes.GetEnumerator()) {
    $size = $entry.Value
    $bitmap = [Drawing.Bitmap]::new($size, $size, [Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $green = [Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml('#00843D'))
    $white = [Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml('#FFFFFF'))
    try {
        $graphics.SmoothingMode = [Drawing.Drawing2D.SmoothingMode]::AntiAlias
        $graphics.Clear([Drawing.ColorTranslator]::FromHtml('#FAFBFA'))
        $margin = [single]($size * 0.12)
        $graphics.FillRectangle($green, $margin, $margin, [single]($size - 2 * $margin), [single]($size - 2 * $margin))
        $bar = [single]($size * 0.08)
        $left = [single]($size * 0.28)
        $top = [single]($size * 0.26)
        $graphics.FillRectangle($white, $left, $top, $bar, [single]($size * 0.48))
        $graphics.FillRectangle($white, $left, $top, [single]($size * 0.30), $bar)
        $graphics.FillRectangle($white, $left, [single]($size * 0.46), [single]($size * 0.30), $bar)
        $graphics.FillRectangle($white, $left, [single]($size * 0.66), [single]($size * 0.30), $bar)
        $graphics.FillRectangle($white, [single]($size * 0.56), $top, $bar, [single]($size * 0.48))
        $bitmap.Save((Join-Path $Destination $entry.Key), [Drawing.Imaging.ImageFormat]::Png)
    } finally {
        $white.Dispose()
        $green.Dispose()
        $graphics.Dispose()
        $bitmap.Dispose()
    }
}
