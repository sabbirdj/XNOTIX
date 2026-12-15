# Builds the phone app as dist\XNOTIX.apk, and its add-ons next to it, with the Android SDK tools and the Java
# and Kotlin that come with Android Studio. Needs no Gradle and downloads nothing.
#
#   powershell -ExecutionPolicy Bypass -File android\build.ps1
#
#   -Studio [folder]    where Android Studio is, if it isn't in the usual place
#   -Sdk [folder]       where the Android SDK is, if it isn't in the usual place or in ANDROID_HOME
#   -Java [folder]      use this Java instead of the one in Android Studio
#   -Kotlin [folder]    use this Kotlin compiler instead of the one in Android Studio. With both, Android
#                       Studio isn't needed.
#   -Keystore [file]    the key that signs the app, also read from XNOTIX_KEYSTORE. Its password comes
#                       from XNOTIX_KEY_PASSWORD. Without one, a test key is made.
#   -Alias [name]       the name of the key in that file

param(
    [string]$Studio,
    [string]$Sdk,
    [string]$Java,
    [string]$Kotlin,
    [string]$Keystore = $env:XNOTIX_KEYSTORE,
    [string]$Alias = 'androiddebugkey'
)

$ErrorActionPreference = 'Stop'

function Find-Folder([string]$What, [string[]]$Places, [string]$Inside, [string]$Option) {
    foreach ($place in $Places) {
        if ($place -and (Test-Path -LiteralPath (Join-Path $place $Inside))) { return $place }
    }
    throw "$What wasn't found. Say where it is with $Option."
}

if (-not ($Java -and $Kotlin)) {
    $Studio = Find-Folder 'Android Studio' @($Studio, "$env:ProgramFiles\Android\Android Studio", "$env:LOCALAPPDATA\Programs\Android Studio") 'plugins\Kotlin\kotlinc' '-Studio'
    if (-not $Java) { $Java = Join-Path $Studio 'jbr' }
    if (-not $Kotlin) { $Kotlin = Join-Path $Studio 'plugins\Kotlin\kotlinc' }
}
$Sdk = Find-Folder 'The Android SDK with platform android-36' @($Sdk, $env:ANDROID_HOME, $env:ANDROID_SDK_ROOT, "$env:LOCALAPPDATA\Android\Sdk") 'platforms\android-36\android.jar' '-Sdk'
$newest = Get-ChildItem -LiteralPath (Join-Path $Sdk 'build-tools') -Directory | Where-Object { $_.Name -match '^\d+(\.\d+)+$' } | Sort-Object { [version]$_.Name } | Select-Object -Last 1
if (-not $newest) { throw 'The Android SDK has no build tools. Install them in Android Studio, under SDK Manager > SDK Tools.' }

$project = Split-Path $PSScriptRoot
$main = Join-Path $PSScriptRoot 'app\src\main'
$build = Join-Path $PSScriptRoot 'build'
$tools = $newest.FullName
$androidJar = Join-Path $Sdk 'platforms\android-36\android.jar'
# Reads QR codes. Open source, Apache License 2.0: https://github.com/zxing/zxing
$zxing = Join-Path $PSScriptRoot 'libs\zxing-core-3.5.0.jar'
$apk = Join-Path $project 'dist\XNOTIX.apk'

$testKey = -not $Keystore
if ($testKey) { $Keystore = Join-Path $PSScriptRoot 'debug.keystore' }
elseif (-not (Test-Path -LiteralPath $Keystore)) { throw "There is no key at $Keystore." }
if ($testKey -or -not $env:XNOTIX_KEY_PASSWORD) { $env:XNOTIX_KEY_PASSWORD = 'android' }

$env:JAVA_HOME = $Java
$env:PATH = "$env:JAVA_HOME\bin;$env:PATH"

function Invoke-Step([string]$Name, [scriptblock]$Command) {
    Write-Host $Name
    & $Command
    if ($LASTEXITCODE -ne 0) { throw "$Name failed with exit code $LASTEXITCODE" }
}

if (Test-Path -LiteralPath $build) { Remove-Item -LiteralPath $build -Recurse -Force }
New-Item -ItemType Directory -Force -Path $build, "$build\dex", (Split-Path $apk) | Out-Null

Invoke-Step 'Compiling resources' {
    & "$tools\aapt2.exe" compile --dir "$main\res" -o "$build\res.zip"
}
Invoke-Step 'Linking resources' {
    & "$tools\aapt2.exe" link -I $androidJar --manifest "$main\AndroidManifest.xml" --java "$build\gen" -o "$build\unaligned.apk" "$build\res.zip"
}
Invoke-Step 'Compiling resource names' {
    & "$env:JAVA_HOME\bin\javac.exe" --release 17 -d "$build\names" "$build\gen\app\xnotix\R.java"
}
Invoke-Step 'Compiling Kotlin' {
    # Runs the compiler directly because the bundled kotlinc.bat can't find its own files.
    & "$env:JAVA_HOME\bin\java.exe" -cp "$kotlin\lib\kotlin-compiler.jar" org.jetbrains.kotlin.cli.jvm.K2JVMCompiler "$main\kotlin" -kotlin-home $kotlin -classpath "$androidJar;$zxing;$build\names" -no-jdk -jvm-target 17 -d "$build\classes.jar"
}
Invoke-Step 'Converting to Android bytecode' {
    # d8 can be older than the Kotlin compiler and then prints thousands of harmless warnings about
    # Kotlin metadata, which only reflection uses. They go to a log, shown if the step fails.
    $ErrorActionPreference = 'Continue'
    $names = Get-ChildItem "$build\names" -Recurse -Filter *.class | ForEach-Object FullName
    & "$tools\d8.bat" --release --min-api 29 --lib $androidJar --output "$build\dex" $names "$build\classes.jar" "$kotlin\lib\kotlin-stdlib.jar" $zxing *> "$build\d8.log"
    if ($LASTEXITCODE -ne 0) { Get-Content "$build\d8.log" -Tail 40 | Write-Host }
}

Write-Host 'Packaging'
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::Open("$build\unaligned.apk", 'Update')
try {
    foreach ($dex in Get-ChildItem "$build\dex\*.dex") {
        [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $dex.FullName, $dex.Name)
    }
} finally {
    $zip.Dispose()
}

Invoke-Step 'Aligning' {
    & "$tools\zipalign.exe" -f 4 "$build\unaligned.apk" $apk
}

# Keep the key: Android only installs an update that is signed with the same one.
if ($testKey -and -not (Test-Path -LiteralPath $Keystore)) {
    Invoke-Step 'Creating a test signing key' {
        & "$env:JAVA_HOME\bin\keytool.exe" -genkeypair -keystore $Keystore -storepass android -keypass android -alias $Alias -keyalg RSA -keysize 2048 -validity 10000 -dname 'CN=Android Debug,O=Android,C=US'
    }
}
Invoke-Step 'Signing' {
    & "$tools\apksigner.bat" sign --ks $Keystore --ks-pass env:XNOTIX_KEY_PASSWORD --ks-key-alias $Alias $apk
}
# Only for updating over a cable, and nobody needs it.
Remove-Item -LiteralPath "$apk.idsig" -ErrorAction SilentlyContinue

# The add-ons in addons, like the one for Truecaller. They aren't apps of their own: XNOTIX installs them into itself
# (see AddOns.kt). Android only takes one with the same signature and version, so they're always built together.
$android = 'http://schemas.android.com/apk/res/android'
$manifest = ([xml](Get-Content -LiteralPath "$main\AndroidManifest.xml" -Raw)).manifest
foreach ($addOn in Get-ChildItem -LiteralPath (Join-Path $PSScriptRoot 'addons') -Directory -ErrorAction SilentlyContinue) {
    $name = $addOn.Name
    $work = Join-Path $build "addon-$name"
    $addOnApk = Join-Path $project "dist\XNOTIX-$((Get-Culture).TextInfo.ToTitleCase($name))-addon.apk"
    New-Item -ItemType Directory -Force -Path "$work\dex" | Out-Null
    Invoke-Step "Add-on ${name}: compiling resources" {
        & "$tools\aapt2.exe" compile --dir "$($addOn.FullName)\res" -o "$work\res.zip"
    }
    Invoke-Step "Add-on ${name}: linking resources" {
        # Its resources get their own number, next to the app's 0x7f, and may use the app's.
        & "$tools\aapt2.exe" link -I $androidJar -I "$build\unaligned.apk" --manifest "$($addOn.FullName)\AndroidManifest.xml" --package-id 0x80 --version-code $manifest.GetAttribute('versionCode', $android) --version-name $manifest.GetAttribute('versionName', $android) -o "$work\unaligned.apk" "$work\res.zip"
    }
    Invoke-Step "Add-on ${name}: compiling Kotlin" {
        & "$env:JAVA_HOME\bin\java.exe" -cp "$kotlin\lib\kotlin-compiler.jar" org.jetbrains.kotlin.cli.jvm.K2JVMCompiler "$($addOn.FullName)\kotlin" -kotlin-home $kotlin -classpath "$androidJar;$build\classes.jar" -no-jdk -jvm-target 17 -d "$work\classes.jar"
    }
    Invoke-Step "Add-on ${name}: converting to Android bytecode" {
        # Only its own code. Kotlin's library and everything else come from the app.
        $ErrorActionPreference = 'Continue'
        & "$tools\d8.bat" --release --min-api 29 --lib $androidJar --classpath "$build\classes.jar" --classpath "$kotlin\lib\kotlin-stdlib.jar" --output "$work\dex" "$work\classes.jar" *> "$work\d8.log"
        if ($LASTEXITCODE -ne 0) { Get-Content "$work\d8.log" -Tail 40 | Write-Host }
    }
    $zip = [System.IO.Compression.ZipFile]::Open("$work\unaligned.apk", 'Update')
    try {
        foreach ($dex in Get-ChildItem "$work\dex\*.dex") {
            [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $dex.FullName, $dex.Name)
        }
    } finally {
        $zip.Dispose()
    }
    Invoke-Step "Add-on ${name}: aligning" { & "$tools\zipalign.exe" -f 4 "$work\unaligned.apk" $addOnApk }
    Invoke-Step "Add-on ${name}: signing" {
        & "$tools\apksigner.bat" sign --ks $Keystore --ks-pass env:XNOTIX_KEY_PASSWORD --ks-key-alias $Alias $addOnApk
    }
    Remove-Item -LiteralPath "$addOnApk.idsig" -ErrorAction SilentlyContinue
    Write-Host "Done: $addOnApk"
}

Write-Host "`nDone: $apk"
if ($testKey) { Write-Host 'Signed with a test key. Use your own key for an app that you give to others.' }
