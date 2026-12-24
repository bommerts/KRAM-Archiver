# Use -Standalone for portable programs or -Installer for the shared-engine package.
[CmdletBinding(DefaultParameterSetName = 'Shared')]
param(
    [Parameter(ParameterSetName = 'Shared')] [switch] $Installer,
    [Parameter(ParameterSetName = 'Portable')] [switch] $Standalone
)
$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
try {
    $target = Join-Path $PSScriptRoot 'target'
    $metadata = cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'Cannot read Cargo package version.' }
    $version = ($metadata.packages | Where-Object name -eq 'kram').version
    if ($Standalone) {
        $target = Join-Path $target 'standalone'
        $names = 'kram.exe', 'kramgui.exe'
        cargo build -p kram --bins --features standalone --release --locked --target-dir $target
    } else {
        $names = 'KramEngine.dll', 'kram.exe', 'kramgui.exe', 'KramShellExt.dll'
        cargo build --workspace --release --locked --target-dir $target
    }
    if ($LASTEXITCODE -ne 0) { throw 'Rust build failed.' }

    $files = foreach ($name in $names) {
        $from = Get-Item -LiteralPath (Join-Path $target "release\$name")
        if ($from.VersionInfo.ProductVersion -ne $version -or $from.VersionInfo.FileVersion -ne $version) {
            throw "$name does not have version $version."
        }
        $from
    }
    # Check the whole set before replacing any files. A running
    # client or Explorer may still have one of the current files open.
    $updates = foreach ($file in $files) {
        $path = Join-Path $PSScriptRoot $file.Name
        if ([IO.File]::Exists($path)) {
            if ((Get-FileHash -LiteralPath $path).Hash -eq (Get-FileHash -LiteralPath $file.FullName).Hash) {
                continue
            }
            [IO.File]::Open($path, 'Open', 'Write', 'Read').Dispose()
        }
        $file
    }
    foreach ($file in $updates) {
        Copy-Item -LiteralPath $file.FullName -Destination (Join-Path $PSScriptRoot $file.Name) -Force
    }
    # Only retire a previous engine that matches this checkout's build.
    # The Explorer extension is independent and may still be registered.
    if ($Standalone -and (Test-Path -LiteralPath '.\KramEngine.dll' -PathType Leaf) -and
        (Test-Path -LiteralPath '.\target\release\KramEngine.dll' -PathType Leaf) -and
        (Get-FileHash -LiteralPath '.\KramEngine.dll').Hash -eq
        (Get-FileHash -LiteralPath '.\target\release\KramEngine.dll').Hash) {
        Remove-Item -LiteralPath '.\KramEngine.dll'
    }
    Get-Item -LiteralPath $names | Select-Object FullName, Length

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
