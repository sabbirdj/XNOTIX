# Builds dist\XNOTIX-Store.msix: the widget as a package for the Microsoft Store. The Store signs it, so it can't be
# installed by itself. Needs makeappx.exe and makepri.exe, which come with the Windows SDK and with the package
# Microsoft.Windows.SDK.BuildTools on nuget.org.
#
#   powershell -ExecutionPolicy Bypass -File windows\build-store.ps1 -Identity store-identity.json
#
#   -Identity [file]    what Partner Center says under "Product identity", as JSON with Name, Publisher and
#                       PublisherName. Without it, the package is only good for trying it out.
#   -Tools [folder]     where makeappx.exe and makepri.exe are, if not in the Windows SDK
#   -Out [file]         put the package somewhere else

param([string]$Identity, [string]$Tools, [string]$Out)

$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot
if (-not $Out) { $Out = Join-Path $project 'dist\XNOTIX-Store.msix' }
if (-not $Tools) {
    $found = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" -ErrorAction SilentlyContinue | Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
    if (-not $found) { throw 'makeappx.exe is missing. Install the Windows SDK, or say with -Tools where it is.' }
    $Tools = $found.DirectoryName
}
$who = if ($Identity) { Get-Content -Raw -Encoding UTF8 -LiteralPath $Identity | ConvertFrom-Json } else { [pscustomobject]@{ Name = 'XNOTIX.Test'; Publisher = 'CN=XNOTIX Test'; PublisherName = 'XNOTIX Test' } }
foreach ($part in 'Name', 'Publisher', 'PublisherName') { if (-not $who.$part) { throw "$Identity doesn't say $part." } }

$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $PSScriptRoot 'target' }
$package = Join-Path $target 'store-package'

function Invoke-Tool([string]$name) {
    $said = & (Join-Path $Tools $name) @args 2>&1
    if ($LASTEXITCODE -ne 0) { $said | Out-Host; throw "$name stopped with an error." }
}

# Draws the biggest picture in the icon, as a square with empty space around it.
Add-Type -AssemblyName System.Drawing
function Save-Logo([System.Drawing.Image]$logo, [string]$file, [int]$side, [double]$part) {
    $picture = New-Object System.Drawing.Bitmap $side, $side
    $canvas = [System.Drawing.Graphics]::FromImage($picture)
    $canvas.InterpolationMode = 'HighQualityBicubic'
    $canvas.PixelOffsetMode = 'HighQuality'
    $size = [int][Math]::Round($side * $part)
    $edge = [int][Math]::Floor(($side - $size) / 2)
    # Without this, the edges mix with the nothing around the picture.
    $wrap = New-Object System.Drawing.Imaging.ImageAttributes
    $wrap.SetWrapMode('TileFlipXY')
    $place = New-Object System.Drawing.Rectangle $edge, $edge, $size, $size
    $canvas.DrawImage($logo, $place, 0, 0, $logo.Width, $logo.Height, 'Pixel', $wrap)
    $canvas.Dispose()
    $picture.Save((Join-Path $package "Assets\$file"), [System.Drawing.Imaging.ImageFormat]::Png)
    $picture.Dispose()
}

Push-Location $PSScriptRoot
try {
    $version = [regex]::Match((Get-Content -Raw Cargo.toml), '(?m)^version = "([\d.]+)"').Groups[1].Value
    cargo build --release --locked --bin XNOTIX
    if ($LASTEXITCODE -ne 0) { throw 'cargo stopped with an error.' }

    if (Test-Path -LiteralPath $package) { Remove-Item -LiteralPath $package -Recurse -Force }
    New-Item -ItemType Directory -Force (Join-Path $package 'Assets'), (Split-Path $Out) | Out-Null
    Copy-Item -LiteralPath (Join-Path $target 'x86_64-pc-windows-gnullvm\release\XNOTIX.exe') $package
    Copy-Item -LiteralPath (Join-Path $project 'LICENSE'), (Join-Path $project 'THIRD-PARTY-NOTICES.md') $package

    $manifest = Get-Content -Raw -Encoding UTF8 AppxManifest.xml
    foreach ($part in @{ Name = $who.Name; Publisher = $who.Publisher; PublisherName = $who.PublisherName; Version = $version }.GetEnumerator()) {
        $manifest = $manifest.Replace("{$($part.Key)}", [Security.SecurityElement]::Escape($part.Value))
    }
    [IO.File]::WriteAllText((Join-Path $package 'AppxManifest.xml'), $manifest)

    # The last entry is the biggest. It's a PNG.
    $icon = [IO.File]::ReadAllBytes((Join-Path $PSScriptRoot 'assets\app.ico'))
    $biggest = 0..([BitConverter]::ToUInt16($icon, 4) - 1) | Sort-Object { [BitConverter]::ToInt32($icon, 14 + 16 * $_) } | Select-Object -Last 1
    $bytes = New-Object IO.MemoryStream -ArgumentList $icon, ([BitConverter]::ToInt32($icon, 18 + 16 * $biggest)), ([BitConverter]::ToInt32($icon, 14 + 16 * $biggest))
    $logo = [System.Drawing.Image]::FromStream($bytes)
    foreach ($scale in 100, 200) {
        Save-Logo $logo "StoreLogo.scale-$scale.png" (50 * $scale / 100) 1
        Save-Logo $logo "Icon.scale-$scale.png" (44 * $scale / 100) 1
        Save-Logo $logo "Tile.scale-$scale.png" (150 * $scale / 100) 0.6
    }
    # "Unplated" ones have no colored square behind them in the taskbar and the Start menu.
    foreach ($side in 16, 20, 24, 30, 32, 36, 40, 48, 64, 256) {
        foreach ($kind in '', '_altform-unplated', '_altform-lightunplated') { Save-Logo $logo "Icon.targetsize-$side$kind.png" $side 1 }
    }
    $logo.Dispose()

    # The list of all pictures, so that Windows finds the right size.
    $list = Join-Path $target 'store-priconfig.xml'
    Invoke-Tool makepri.exe createconfig /cf $list /dq en-US /o
    # Everything belongs into one file. Otherwise the bigger pictures would need a package of their own.
    $config = [xml](Get-Content -Raw -LiteralPath $list)
    $packaging = $config.SelectSingleNode('//packaging')
    if ($packaging) { [void]$packaging.ParentNode.RemoveChild($packaging) }
    $config.Save($list)
    Invoke-Tool makepri.exe new /pr $package /cf $list /mn (Join-Path $package 'AppxManifest.xml') /of (Join-Path $package 'resources.pri') /o

    Invoke-Tool makeappx.exe pack /d $package /p $Out /o
}
finally { Pop-Location }
"{0}  ({1:N1} MB, version {2}.0, {3})" -f $Out, ((Get-Item -LiteralPath $Out).Length / 1MB), $version, $who.Name
