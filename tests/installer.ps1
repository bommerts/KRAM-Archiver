#requires -Version 7.4
# Install, update and remove the Windows installer in dist the way a user would.
# The update starts from the newest release before it, while the old window is open.
# This replaces the installed KRAM and its Explorer menus, so it only runs on the throwaway
# machines of GitHub Actions. It needs a token in GH_TOKEN to download the older installer.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
if (!$IsWindows -or $env:GITHUB_ACTIONS -ne 'true') {
    throw 'This test changes the installed KRAM. It only runs on GitHub Actions.'
}
$repo = Split-Path $PSScriptRoot
$app = Join-Path $env:LOCALAPPDATA 'Programs\KRAM Archiver'
$listed = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{B7D54E1A-9F3C-4B28-8C6E-2D9F4A1E6B72}_is1'
$menuClass = '7E4A91B2-5C3D-4F8E-9A12-3B6D8E0F4C22'
$preferences = 'HKEY_CURRENT_USER\Software\KRAM'
$isoKey = 'HKEY_CURRENT_USER\Software\Classes\.iso'
$originalIsoHandler = [Microsoft.Win32.Registry]::GetValue($isoKey, '', $null)
# Query the same file association handlers Explorer uses, including the full
# executable path. No need to display the chooser or pick a different default.
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class KramIsoHandlers {
    [ComImport, Guid("973810AE-9599-4B88-9E4D-6EE98C9552DA"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IEnumAssocHandlers {
        [PreserveSig] int Next(uint count, out IAssocHandler item, out uint fetched);
    }

    [ComImport, Guid("F04061AC-1659-4A3F-A954-775AA57FC083"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IAssocHandler {
        [PreserveSig] int GetName([MarshalAs(UnmanagedType.LPWStr)] out string name);
    }

    [DllImport("shell32.dll", CharSet=CharSet.Unicode, ExactSpelling=true)]
    static extern int SHAssocEnumHandlers(string ext, uint filter, out IEnumAssocHandlers handlers);

    [DllImport("shlwapi.dll", CharSet=CharSet.Unicode)]
    static extern int AssocQueryString(uint flags, uint kind, string ext, string verb, StringBuilder data, ref uint length);

    static string Query(uint kind, string verb) {
        var value = new StringBuilder(1024);
        uint length = (uint)value.Capacity;
        return AssocQueryString(0, kind, ".iso", verb, value, ref length) == 0 ? value.ToString() : null;
    }

    public static string DefaultProgram() => Query(20, null); // ASSOCSTR_PROGID
    public static string MountHandler() => Query(18, "mount"); // ASSOCSTR_DELEGATEEXECUTE

    public static string[] Programs() {
        var paths = new List<string>();
        Marshal.ThrowExceptionForHR(SHAssocEnumHandlers(".iso", 0, out var handlers));
        try {
            while (true) {
                Marshal.ThrowExceptionForHR(handlers.Next(1, out var item, out uint fetched));
                if (fetched == 0) break;
                try {
                    if (item.GetName(out string path) == 0) paths.Add(path);
                } finally { Marshal.ReleaseComObject(item); }
            }
        } finally { Marshal.ReleaseComObject(handlers); }
        return paths.ToArray();
    }
}
'@
function Get-IsoState {
    $type = [Microsoft.Win32.Registry]::GetValue('HKEY_CLASSES_ROOT\.iso', '', $null)
    $choice = [Microsoft.Win32.Registry]::GetValue('HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.iso\UserChoice', 'ProgId', $null)
    $program = [KramIsoHandlers]::DefaultProgram()
    $mount = [KramIsoHandlers]::MountHandler()
    "ISO type '$type', user choice '$choice', default '$program', Mount '$mount'"
}
$originalIsoState = Get-IsoState
Write-Host "Before setup: $originalIsoState"
$formats = 'krm', 'zip', 'rar', 'arj'
$work = (New-Item -ItemType Directory -Path "$env:RUNNER_TEMP\kram-installer").FullName

function Assert-That([bool] $Ok, [string] $Text, $Found) {
    if (!$Ok) { throw "Not true: $Text. Found: $Found" }
    Write-Host "ok  $Text"
}

function Wait-Until([scriptblock] $Condition, [int] $Seconds) {
    $limit = [DateTime]::UtcNow.AddSeconds($Seconds)
    while (!(& $Condition)) {
        if ([DateTime]::UtcNow -gt $limit) { return $false }
        Start-Sleep -Milliseconds 250
    }
    $true
}

# Run setup or the uninstaller without questions. Show its log if it fails or hangs.
function Invoke-Setup([string] $File, [string[]] $More = @()) {
    $log = "$work\setup.log"
    $arguments = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=`"$log`"") + $More
    $process = Start-Process -FilePath $File -ArgumentList $arguments -PassThru
    $null = $process.Handle # Without this the exit code is lost.
    $ended = $process.WaitForExit(180000)
    if (!$ended) { $process.Kill($true) }
    if (!$ended -or $process.ExitCode) {
        Get-Content -LiteralPath $log -Tail 60 -ErrorAction Ignore | Write-Host
        throw "$(Split-Path $File -Leaf) $(if ($ended) { "failed with $($process.ExitCode)" } else { 'did not end' })."
    }
}

# Everything Explorer reads that mentions KRAM, except for Windows' own notes in Local Settings
# (and the empty .kram entry that 1.4.0 and earlier leave behind on removal).
function Get-ExplorerEntries {
    $allowLegacyKram = $new -and ([version] $new -le [version] '1.4.0')
    foreach ($key in 'Classes', 'RegisteredApplications', 'KRAM\Capabilities') {
        reg.exe query "HKCU\Software\$key" /s /f KRAM 2>$null | Where-Object {
            $_ -like 'HKEY_*' -and $_ -notlike '*\Classes\Local Settings\*' -and
                (!$allowLegacyKram -or $_ -notlike '*\.kram')
        }
    }
}

# The Windows 11 menu comes from a package, which only Windows PowerShell can list directly.
function Get-MenuVersion {
    "$(powershell.exe -NoProfile -Command '(Get-AppxPackage -Name KRAM.ShellExtension).Version')".Trim()
}

function Get-PathCount {
    $path = (Get-Item HKCU:\Environment).GetValue('Path', '', 'DoNotExpandEnvironmentNames')
    @($path -split ';' -eq $app).Count
}

function Get-Listing([string] $Folder) {
    (Get-ChildItem -LiteralPath $Folder -Recurse -Force -File | ForEach-Object {
        "$([IO.Path]::GetRelativePath($Folder, $_.FullName)) $((Get-FileHash -LiteralPath $_.FullName).Hash)"
    } | Sort-Object) -join "`n"
}

function Invoke-Kram([string[]] $Arguments) {
    $result = & "$app\kram.exe" @Arguments 2>&1
    if ($LASTEXITCODE) { throw "kram $Arguments failed with $LASTEXITCODE. $result" }
}

function Assert-Installed([string] $Version) {
    foreach ($name in 'kram.exe', 'kramgui.exe', 'KramEngine.dll', 'KramShellExt.dll') {
        $found = (Get-Item -LiteralPath "$app\$name" -ErrorAction Ignore).VersionInfo.ProductVersion
        Assert-That ($found -eq $Version) "$name is version $Version" $found
    }
    $found = & "$app\kram.exe" --version
    Assert-That ($found -eq "kram $Version") 'the CLI starts and names the same version' $found
    $found = (Get-ItemProperty -LiteralPath $listed -ErrorAction Ignore).DisplayVersion
    Assert-That ($found -eq $Version) "Windows lists KRAM $Version" $found
    $found = Get-PathCount
    Assert-That ($found -eq 1) 'PATH has the program folder once' $found
    $entries = Get-ExplorerEntries
    $expected = @(
        '*\shell\KRAM', 'Directory\shell\KRAM', 'Folder\shellex\DragDropHandlers\KRAM',
        'SystemFileAssociations\.kram\shell\KRAM_Extract',
        'SystemFileAssociations\.krm\shell\KRAM_Extract',
        '.krm', '.zip', '.rar', '.arj'
    )
    if ([version] $Version -gt [version] '1.4.0') {
        $expected += '.kram'
    }
    if ([version] $Version -ge [version] '1.6.0') {
        $expected += 'SystemFileAssociations\.iso\shell\KRAM_Extract'
        $handler = [Microsoft.Win32.Registry]::GetValue($isoKey, '', $null)
        Assert-That ($handler -ceq $originalIsoHandler) 'the default ISO handler is unchanged' $handler
    }
    if ([version] $Version -ge [version] '1.6.1') {
        $state = Get-IsoState
        Write-Host "After setup: $state"
        $key = Get-Item -LiteralPath 'HKCU:\Software\Classes\.iso\OpenWithProgids'
        try { $kind = $key.GetValueKind('KRAM.ISO') } finally { $key.Close() }
        Assert-That ($kind -eq [Microsoft.Win32.RegistryValueKind]::None) 'KRAM.ISO is an Open with option' $kind
        $types = Get-Item -LiteralPath 'HKCU:\Software\Classes\Applications\kramgui.exe\SupportedTypes'
        try { $supported = $types.GetValueNames() } finally { $types.Close() }
        Assert-That ($supported -contains '.iso') 'the desktop app advertises ISO support'
        $programId = [Microsoft.Win32.Registry]::GetValue("$preferences\Capabilities\FileAssociations", '.iso', $null)
        Assert-That ($programId -ceq 'KRAM.ISO') 'KRAM advertises ISO in Windows Default Apps' $programId
        $command = [Microsoft.Win32.Registry]::GetValue('HKEY_CURRENT_USER\Software\Classes\KRAM.ISO\shell\open\command', '', $null)
        Assert-That ($command -ieq ('"{0}\kramgui.exe" "%1"' -f $app)) 'the ISO command quotes both paths' $command
        $programs = [KramIsoHandlers]::Programs()
        Assert-That ($programs -contains "$app\kramgui.exe") 'Windows offers the installed KRAM in Open with for ISO' $programs
        Assert-That ($state -ceq $originalIsoState) 'Windows keeps the ISO default and Mount handler' $state
    }
    foreach ($name in $expected) {
        Assert-That ($entries -contains "HKEY_CURRENT_USER\Software\Classes\$name") "Explorer has $name" $entries
    }
    $found = Get-MenuVersion
    Assert-That ($found -eq "$Version.0") "the Windows 11 menu is version $Version" $found
    # Use another process. Setup closes every program that still holds one of its files.
    $found = pwsh -NoProfile -Command "`$null -ne [Activator]::CreateInstance([Type]::GetTypeFromCLSID('$menuClass'))" 2>&1
    Assert-That ("$found" -eq 'True') 'Windows can load the Explorer extension' $found
}

function Remove-Kram {
    # An update that was downloaded but never installed has to go as well.
    $saved = 'txt', 'exe', 'exe.part' | ForEach-Object { "$env:TEMP\KRAM-Update-x64.$_" }
    foreach ($file in $saved) { Set-Content -LiteralPath $file -Value 'test' }
    Invoke-Setup "$app\unins000.exe"
    # The uninstaller finishes in a copy of itself. Windows leaves an empty folder of its own behind.
    $done = Wait-Until { !(Get-ChildItem -LiteralPath $app -Recurse -Force -File -ErrorAction Ignore) } 60
    Assert-That $done 'no program file is left' (Get-ChildItem -LiteralPath $app -Recurse -Force -File -ErrorAction Ignore)
    Assert-That (Wait-Until { (Get-PathCount) -eq 0 } 20) 'PATH is as before' (Get-PathCount)
    $done = Wait-Until { (Test-Path -LiteralPath $saved) -notcontains $true } 20
    Assert-That $done 'the saved update is gone' ($saved | Where-Object { Test-Path -LiteralPath $_ })
    Assert-That (Wait-Until { !(Test-Path -LiteralPath $listed) } 20) 'Windows no longer lists KRAM' $listed
    Assert-That (Wait-Until { !(Get-ExplorerEntries) } 20) 'Explorer has nothing of KRAM' (Get-ExplorerEntries)
    $state = Get-IsoState
    Assert-That ($state -ceq $originalIsoState) 'removal preserves the ISO default and Mount handler' $state
    $key = Get-Item -LiteralPath 'HKCU:\Software\Classes\.iso\OpenWithProgids' -ErrorAction Ignore
    if ($key) {
        try { $remaining = $key.GetValueNames() } finally { $key.Close() }
        Assert-That ($remaining -notcontains 'KRAM.ISO') 'the KRAM ISO Open with entry is gone'
    }
    Assert-That (Wait-Until { !(Get-MenuVersion) } 20) 'the Windows 11 menu is gone' (Get-MenuVersion)
}

$setup = @(Get-Item -Path "$repo\dist\KRAM-Setup-*-x64.exe")
if ($setup.Count -ne 1) { throw 'Expected one Windows installer in dist.' }
$new = $setup[0].Name -replace '^KRAM-Setup-(.+)-x64\.exe$', '$1'
$old = gh release list --limit 100 --exclude-drafts --exclude-pre-releases --json tagName --jq '.[].tagName' |
    ForEach-Object { [version] $_.TrimStart('v') } | Where-Object { $_ -lt [version] $new } | Sort-Object -Bottom 1
if (!$old) { throw "Found no release before $new." }
gh release download "v$old" --pattern "KRAM-Setup-$old-x64.exe" --dir $work
if ($LASTEXITCODE) { throw "Cannot download KRAM $old." }

$data = "$work\data"
$null = New-Item -ItemType Directory -Path "$data\Łódź"
Copy-Item -Recurse -Path "$repo\src", "$repo\docs", "$repo\README.md" -Destination $data
Set-Content -LiteralPath "$data\Łódź\Letter ~1.txt" -Value ('hello ' * 5000)
$files = Get-Listing $data

Write-Host "`nInstall $old"
Assert-That (!(Test-Path -LiteralPath $app) -and !(Get-ExplorerEntries)) 'the machine has no KRAM' (Get-ExplorerEntries)
Invoke-Setup "$work\KRAM-Setup-$old-x64.exe"
Write-Host "After installing $old prior to upgrade: $(Get-IsoState)"
$found = & "$app\kram.exe" --version
Assert-That ($found -eq "kram $old") "KRAM $old works" $found
# Choices of the user. The first one also stops the window from looking for updates.
$choices = @{ AutoUpdate = 0; Theme = 2 }
foreach ($name in $choices.Keys) { [Microsoft.Win32.Registry]::SetValue($preferences, $name, $choices[$name], 'DWord') }
foreach ($format in $formats) { Invoke-Kram 'pack', $data, "$work\old.$format" }

Write-Host "`nUpdate to $new while the window of $old is open"
$window = Start-Process -FilePath "$app\kramgui.exe" -PassThru
$done = Wait-Until { $window.Refresh(); $window.HasExited -or $window.MainWindowHandle -ne 0 } 30
Assert-That ($done -and !$window.HasExited) 'the old window is open' "exited: $($window.HasExited)"
# These are the switches of KRAM's own updater.
Invoke-Setup $setup[0].FullName '/SP-', '/CLOSEAPPLICATIONS', '/FORCECLOSEAPPLICATIONS', '/KRAMUPDATE=1'
Assert-That (Wait-Until { $window.HasExited } 60) 'the old window is closed'
$next = @()
$done = Wait-Until {
    $script:next = @(Get-Process kramgui -ErrorAction Ignore | Where-Object { $_.MainWindowHandle -ne 0 })
    $next.Count
} 60
Assert-That ($done -and $next.Count -eq 1) 'one new window opens by itself' "$($next.Count) windows"
$found = $next[0].MainModule.FileVersionInfo.ProductVersion
Assert-That ($found -eq $new) "it is KRAM $new" $found
Assert-Installed $new
foreach ($name in $choices.Keys) {
    $found = [Microsoft.Win32.Registry]::GetValue($preferences, $name, $null)
    Assert-That ($found -eq $choices[$name]) "the setting $name is kept" $found
}
$null = $next[0].CloseMainWindow()
Assert-That ($next[0].WaitForExit(20000)) 'the new window closes'

Write-Host "`nUse archives of $old and $new"
foreach ($format in $formats) {
    Invoke-Kram 'verify', "$work\old.$format"
    Invoke-Kram 'unpack', "$work\old.$format", "$work\old-$format"
    Assert-That ((Get-Listing "$work\old-$format") -ceq $files) ".$format of $old unpacks to the same files"
    Invoke-Kram 'pack', $data, "$work\new.$format"
    Invoke-Kram 'unpack', "$work\new.$format", "$work\new-$format"
    Assert-That ((Get-Listing "$work\new-$format") -ceq $files) ".$format of $new unpacks to the same files"
}
$image = "$work\Open with ISO test.iso"
Invoke-Kram 'pack', $data, $image
Invoke-Kram 'verify', $image
Invoke-Kram 'unpack', $image, "$work\new-iso"
Assert-That ((Get-Listing "$work\new-iso") -ceq $files) "ISO of $new restores the same paths and hashes"
if ([version] $new -ge [version] '1.6.1') {
    $handler = [KramIsoHandlers]::Programs() | Where-Object { $_ -eq "$app\kramgui.exe" } | Select-Object -First 1
    Assert-That (!!$handler) 'found the registered desktop program for the ISO open test'
    $rows = 1 + @(Get-ChildItem -LiteralPath $data).Count # Plus the parent row.
    & "$PSScriptRoot\desktop.ps1" -Candidate $handler -OpenArchive $image -ExpectedRows $rows
}

Write-Host "`nRemove $new"
Remove-Kram

Write-Host "`nInstall $new on a machine without KRAM and remove it"
Invoke-Setup $setup[0].FullName
Assert-Installed $new
Remove-Kram
'All installer checks passed.'
