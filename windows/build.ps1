# Builds dist\XNOTIX-Setup.exe: one file with the widget and the phone app inside.
# Build the phone app first, with android\build.ps1.
#
#   powershell -ExecutionPolicy Bypass -File windows\build.ps1
#
#   -Apk [file]         take the phone app from somewhere else
#   -Out [file]         put the setup program somewhere else
#   -Keystore [file]    the key that signs it as an update, also read from XNOTIX_KEYSTORE. Its password comes from
#                       XNOTIX_KEY_PASSWORD. Without one it can be installed, but no widget takes it as an update.
#   -Snapshots          for tests: both programs can write what they show to a file, and the widget takes updates
#                       from anywhere. Never give that one to anybody.

param([string]$Apk, [string]$Out, [string]$Keystore = $env:XNOTIX_KEYSTORE, [switch]$Snapshots)

$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot
if (-not $Apk) { $Apk = Join-Path $project 'dist\XNOTIX.apk' }
if (-not $Out) { $Out = Join-Path $project 'dist\XNOTIX-Setup.exe' }
if (-not (Test-Path -LiteralPath $Apk)) { throw 'The phone app is missing. Run android\build.ps1 first.' }

$triple = 'x86_64-pc-windows-gnullvm'
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $PSScriptRoot 'target' }
$release = Join-Path $target "$triple\release"
$payload = Join-Path $PSScriptRoot 'payload'

function Invoke-Cargo {
    cargo @args
    if ($LASTEXITCODE -ne 0) { throw 'cargo stopped with an error.' }
}

# Rust gets its version and the target by itself, but not the libraries that take the place of MinGW.
function Add-Libraries {
    $sysroot = rustc --print sysroot
    if ($LASTEXITCODE -ne 0) { throw 'Rust is missing. Get it from https://rustup.rs' }
    if (Test-Path -LiteralPath (Join-Path $sysroot "lib\rustlib\$triple\lib\self-contained\libunwind.a")) { return }
    rustup component add rust-mingw --target $triple
    if ($LASTEXITCODE -ne 0) { throw 'Rust has no libraries for this build. Run "rustup set default-host x86_64-pc-windows-gnu" and try again.' }
}

# The many parts of other people that a build uses don't need to see this.
$password = $env:XNOTIX_KEY_PASSWORD
$env:XNOTIX_KEY_PASSWORD = $null

Push-Location $PSScriptRoot
try {
    Add-Libraries
    # The widget goes inside the setup program, so it has to be finished first.
    $features = @(if ($Snapshots) { '--features', 'snapshots' })
    Invoke-Cargo build --release --locked --bin XNOTIX @features
    New-Item -ItemType Directory -Force $payload, (Split-Path $Out) | Out-Null
    Copy-Item -LiteralPath (Join-Path $release 'XNOTIX.exe') $payload -Force
    Copy-Item -LiteralPath $Apk (Join-Path $payload 'XNOTIX.apk') -Force

    $features = if ($Snapshots) { 'setup,snapshots' } else { 'setup' }
    Invoke-Cargo build --release --locked --bin XNOTIX-Setup --features $features
    Copy-Item -LiteralPath (Join-Path $release 'XNOTIX-Setup.exe') $Out -Force
}
finally {
    Pop-Location
    $env:XNOTIX_KEY_PASSWORD = $password
    if (Test-Path -LiteralPath $payload) { Remove-Item -LiteralPath $payload -Recurse -Force }
}
if ($Keystore) { & "$PSScriptRoot\sign-update.ps1" -File $Out -Keystore $Keystore }
"{0}  ({1:N1} MB)" -f $Out, ((Get-Item -LiteralPath $Out).Length / 1MB)
