# Build the x64 desktop app, CLI and Explorer library in one release profile.
# Use -Installer to package these exact binaries with Inno Setup 6.
[CmdletBinding()]
param([switch] $Installer)
$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
try {
    $target = Join-Path $PSScriptRoot 'target'
    $metadata = cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'Cannot read Cargo package version.' }
    $version = $metadata.packages[0].version
    cargo build --release --locked --target-dir $target
    if ($LASTEXITCODE -ne 0) { throw 'Rust build failed.' }

    $files = foreach ($name in 'kram.exe', 'kramgui.exe', 'KramShellExt.dll') {
        $from = Get-Item -LiteralPath (Join-Path $target "release\$name")
        if ($from.VersionInfo.ProductVersion -ne $version -or $from.VersionInfo.FileVersion -ne $version) {
            throw "$name does not have version $version."
        }
        $from
    }
    foreach ($file in $files) {
        Copy-Item -LiteralPath $file.FullName -Destination (Join-Path $PSScriptRoot $file.Name) -Force
    }
    Get-Item -LiteralPath '.\kram.exe', '.\kramgui.exe', '.\KramShellExt.dll' |
        Select-Object FullName, Length

    if ($Installer) {
        $iscc = (Get-Command 'ISCC.exe' -CommandType Application -ErrorAction SilentlyContinue |
            Select-Object -First 1).Source
        if (!$iscc) {
            $iscc = @(
                "$([Environment]::GetFolderPath('ProgramFilesX86'))\Inno Setup 6\ISCC.exe"
                "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
                "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
            ) | Where-Object { [IO.File]::Exists($_) } | Select-Object -First 1
        }
        if (!$iscc) { throw 'Inno Setup 6 is required for -Installer.' }
        $null = [IO.Directory]::CreateDirectory((Join-Path $PSScriptRoot 'dist'))
        & $iscc '/Q' "/DMyAppVersion=$version" 'packaging\windows\kram.iss'
        if ($LASTEXITCODE -ne 0) { throw 'Inno Setup failed.' }
        $setup = Get-Item -LiteralPath ".\dist\KRAM-Setup-$version-x64.exe"
        if ($setup.VersionInfo.ProductVersion.Trim() -ne $version -or
            $setup.VersionInfo.FileVersionRaw -ne [version]"$version.0") { throw 'Incorrect setup version.' }
        $setup | Select-Object FullName, Length
    }
} finally {
    Pop-Location
}
