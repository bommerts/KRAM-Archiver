#requires -Version 7.2
using namespace System.Security.Cryptography

[CmdletBinding(DefaultParameterSetName = 'None')]
param(
    [Parameter(ParameterSetName = 'Initialize')] [switch] $InitializeKey,
    [Parameter(ParameterSetName = 'Sign')] [switch] $Sign,
    [Parameter(ParameterSetName = 'Verify')] [switch] $Verify,
    [Parameter(ParameterSetName = 'Verify')] [string] $ExpectedVersion
)
$ErrorActionPreference = 'Stop'
if (!($InitializeKey -or $Sign -or $Verify)) { throw 'Specify -InitializeKey, -Sign or -Verify.' }
$root = Split-Path (Split-Path $PSScriptRoot)
$pin = Join-Path $root 'resources/update-public-key.bin'
$manifest = Join-Path $root 'dist/KRAM-Update-x64.txt'
$keyName = 'KRAM.Archiver.Release.v1'
if ($InitializeKey -or $Sign) {
    if (!$IsWindows) { throw 'The release signing key requires Windows.' }
    $provider = [CngProvider]::MicrosoftSoftwareKeyStorageProvider
}

if ($InitializeKey) {
    if ((Test-Path -LiteralPath $pin) -or [CngKey]::Exists($keyName, $provider)) {
        throw 'The release key or public key file already exists.'
    }
    $options = [CngKeyCreationParameters]::new()
    $options.Provider = $provider
    $options.KeyUsage = [CngKeyUsages]::Signing
    $options.ExportPolicy = [CngExportPolicies]::None
    # Neither overwrite an existing key nor make it machine-wide.
    $options.KeyCreationOptions = [CngKeyCreationOptions]::None
    $key = [CngKey]::Create([CngAlgorithm]::ECDsaP256, $keyName, $options)
    try {
        $blob = $key.Export([CngKeyBlobFormat]::EccPublicBlob)
        $file = [IO.File]::Open($pin, 'CreateNew', 'Write', 'None')
        try { $file.Write($blob, 0, $blob.Length) } finally { $file.Dispose() }
    } catch {
        $key.Delete()
        throw
    } finally { $key.Dispose() }
    Get-Item -LiteralPath $pin
    return
}

$metadata = cargo metadata --manifest-path (Join-Path $root 'Cargo.toml') --format-version 1 --no-deps --locked | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw 'Cannot read Cargo package version.' }
$version = ($metadata.packages | Where-Object name -eq 'kram').version
if ($version -cnotmatch '\A[0-9]+\.[0-9]+\.[0-9]+\z' -or ($ExpectedVersion -and $version -cne $ExpectedVersion)) {
    throw 'Unexpected KRAM version.'
}
$name = "KRAM-Setup-$version-x64.exe"
$setup = Get-Item -LiteralPath (Join-Path $root "dist/$name")
if ($setup.Length -lt 65536 -or $setup.Length -gt 67108864) { throw 'Unexpected installer size.' }
if ($IsWindows -and ($setup.VersionInfo.ProductVersion.Trim() -ne $version -or
    $setup.VersionInfo.FileVersionRaw -ne [version]"$version.0")) { throw 'Incorrect installer version.' }
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $setup.FullName).Hash.ToLowerInvariant()
$body = "KRAM-UPDATE-V1`n$version`n$name`n$($setup.Length)`n$hash`n"
$data = [Text.Encoding]::ASCII.GetBytes($body)
$algorithm = [HashAlgorithmName]::SHA256
$format = [DSASignatureFormat]::IeeeP1363FixedFieldConcatenation

# BCRYPT_ECCPUBLIC_BLOB for P-256 is ECS1, a little-endian length, then big-endian X and Y.
$blob = [IO.File]::ReadAllBytes($pin)
if ($blob.Length -ne 72 -or [BitConverter]::ToString($blob, 0, 8) -cne '45-43-53-31-20-00-00-00') {
    throw 'Invalid KRAM public key.'
}
if ($Sign) {
    $key = [CngKey]::Open($keyName, $provider)
    try {
        $public = $key.Export([CngKeyBlobFormat]::EccPublicBlob)
        if ([Convert]::ToHexString($public) -cne [Convert]::ToHexString($blob)) {
            throw 'The Windows release key does not match the pinned public key.'
        }
        $signer = [ECDsaCng]::new($key)
        try { $signature = $signer.SignData($data, $algorithm, $format) } finally { $signer.Dispose() }
    } finally { $key.Dispose() }
} else {
    # Reconstruct the canonical body from the installer. Reject BOMs, CRLF and extra data.
    if ((Get-Item -LiteralPath $manifest).Length -ne $data.Length + 129) { throw 'Invalid update manifest length.' }
    $text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($manifest))
    if (!$text.StartsWith($body, [StringComparison]::Ordinal) -or
        $text.Substring($body.Length) -cnotmatch '\A([0-9a-f]{128})\n\z') {
        throw 'Update manifest does not match the installer or required format.'
    }
    $signature = [Convert]::FromHexString($Matches[1])
}

$point = [ECPoint]::new()
$point.X = $blob[8..39]
$point.Y = $blob[40..71]
$parameters = [ECParameters]::new()
$parameters.Curve = [ECCurve+NamedCurves]::nistP256
$parameters.Q = $point
$verifier = [ECDsa]::Create($parameters)
try {
    if (!$verifier.VerifyData($data, $signature, $algorithm, $format)) { throw 'Invalid KRAM update signature.' }
} finally { $verifier.Dispose() }
if ($Sign) {
    $hex = [Convert]::ToHexString($signature).ToLowerInvariant()
    [IO.File]::WriteAllText($manifest, "$body$hex`n", [Text.Encoding]::ASCII)
}
Get-Item -LiteralPath $manifest
