# Signs a setup program for Windows, or the program for Linux, so that installed widgets accept it as an update.
# Windows' own signature is a different one. build.ps1 does this when it knows the key.
#
#   $env:XNOTIX_KEY_PASSWORD = '...'
#   powershell -ExecutionPolicy Bypass -File windows\sign-update.ps1 -File dist\XNOTIX-Setup.exe -Keystore my.keystore
#
#   -File [file]        the setup program. Its own version goes into the signature.
#                       For Linux: the program, before linux\package.sh packs it.
#   -Version [version]  only for Linux, because a program for it doesn't say its version
#   -Keystore [file]    the RSA key, also read from XNOTIX_KEYSTORE. The same one that signs the phone app.
#   -SaveKey            don't sign, but put the public part of the key into assets\update-key.bin. Widgets built
#                       after that only accept updates with this key.

param([string]$File, [string]$Version, [string]$Keystore = $env:XNOTIX_KEYSTORE, [switch]$SaveKey)

$ErrorActionPreference = 'Stop'
$publicKey = Join-Path $PSScriptRoot 'assets\update-key.bin'
if (-not $Keystore -or -not (Test-Path -LiteralPath $Keystore)) { throw 'Say where the key is with -Keystore.' }

# Ephemeral: Windows doesn't keep a copy of the key.
$certificate = New-Object Security.Cryptography.X509Certificates.X509Certificate2 (Resolve-Path -LiteralPath $Keystore).ProviderPath, $env:XNOTIX_KEY_PASSWORD, 'EphemeralKeySet'
$rsa = [Security.Cryptography.X509Certificates.RSACertificateExtensions]::GetRSAPrivateKey($certificate)
if (-not $rsa) { throw 'This is not an RSA key.' }
$modulus = $rsa.ExportParameters($false).Modulus

if ($SaveKey) {
    [IO.File]::WriteAllBytes($publicKey, $modulus)
    "The public key is in $publicKey"
    return
}

# With another key, no installed widget would take this update, or any later one.
if ([BitConverter]::ToString($modulus) -ne [BitConverter]::ToString([IO.File]::ReadAllBytes($publicKey))) {
    throw 'This is not the key that the widget expects. With your own key, run this once with -SaveKey and build again.'
}
$path = (Resolve-Path -LiteralPath $File).ProviderPath
$ascii = [Text.Encoding]::ASCII
$mark = $ascii.GetBytes('XNOTIXup')
$bytes = [IO.File]::ReadAllBytes($path)
if ($ascii.GetString($bytes, $bytes.Length - $mark.Length, $mark.Length) -ceq 'XNOTIXup') { throw 'This file is signed already.' }
if ([BitConverter]::ToString($bytes, 0, 4) -eq '7F-45-4C-46') {
    if (-not $Version) { throw 'Say which version this program for Linux is with -Version.' }
} else {
    if ($Version) { throw 'This is no program for Linux. It says its version itself.' }
    if ((Get-AuthenticodeSignature -LiteralPath $path).Status -ne 'NotSigned') {
        throw 'This file has a Windows signature, which would break. The update signature has to go inside of it then.'
    }
    $Version = [Diagnostics.FileVersionInfo]::GetVersionInfo($path).ProductVersion.Trim()
}
if ($Version -notmatch '^\d+(\.\d+)+$' -or $Version.Length -gt 16) { throw "The version $Version can't be used." }

# The file, its version in 16 bytes, the signature of both, and a mark at the very end.
$data = New-Object IO.MemoryStream
$data.Write($bytes, 0, $bytes.Length)
$data.Write($ascii.GetBytes($Version.PadRight(16, [char]0)), 0, 16)
$signature = $rsa.SignData($data.ToArray(), [Security.Cryptography.HashAlgorithmName]::SHA256, [Security.Cryptography.RSASignaturePadding]::Pss)
$data.Write($signature, 0, $signature.Length)
$data.Write($mark, 0, $mark.Length)
[IO.File]::WriteAllBytes($path, $data.ToArray())
"Signed as an update to version $Version"
