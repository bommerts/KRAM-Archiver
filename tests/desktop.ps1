#requires -Version 7.4
# Compare startup through list layout. -Sort also times four Name header clicks per run.
# -Combined checks the desktop launch modes of kram.exe, with an optional baseline.
# -OpenArchive checks that a registered desktop client opens a specific test file.
# No screenshot or first-paint timing.
[CmdletBinding(DefaultParameterSetName = 'Compare')]
param(
    [Parameter(Mandatory, ParameterSetName = 'Compare')]
    [Parameter(ParameterSetName = 'Combined')] [string] $Baseline,
    [string] $Candidate,
    [ValidateRange(100, 25000)] [int] $Files = 25000,
    [ValidateRange(1, 100)] [int] $Runs = 10,
    [switch] $Sort,
    [Parameter(Mandatory, ParameterSetName = 'Combined')] [switch] $Combined,
    [Parameter(Mandatory, ParameterSetName = 'Open')] [string] $OpenArchive,
    [Parameter(Mandatory, ParameterSetName = 'Open')] [int] $ExpectedRows
)
$ErrorActionPreference = 'Stop'
if (!$IsWindows -or ![Environment]::Is64BitProcess) { throw 'Use 64-bit PowerShell on Windows.' }
if (!$Candidate) {
    $Candidate = Join-Path (Split-Path $PSScriptRoot) $(if ($Combined) { 'kram.exe' } else { 'kramgui.exe' })
}
$exe = @{ Rust = (Resolve-Path -LiteralPath $Candidate).ProviderPath }
if ($Baseline) {
    $exe.C = (Resolve-Path -LiteralPath $Baseline).ProviderPath
    if ($exe.C -eq $exe.Rust) { throw 'Select two different builds.' }
}

# Both versions use the same preferences. Do not change them for the test.
$updates = [Microsoft.Win32.Registry]::GetValue('HKEY_CURRENT_USER\Software\KRAM', 'AutoUpdate', 1)
$timeout = if ($null -ne $updates -and $updates -eq 0) { 30000 } else { 850 }

# Look up a hidden top-level window by both class and child process ID.
if (!('Bench.KramWindow' -as [type])) {
    Add-Type -Namespace Bench -Name KramWindow -MemberDefinition @'
[DllImport("kernel32.dll", CharSet=CharSet.Unicode)]
static extern IntPtr LoadLibraryEx(string path, IntPtr file, uint flags);
[DllImport("kernel32.dll", CharSet=CharSet.Unicode)]
static extern IntPtr FindResource(IntPtr module, IntPtr id, IntPtr type);
[DllImport("kernel32.dll")]
static extern IntPtr LoadResource(IntPtr module, IntPtr resource);
[DllImport("kernel32.dll")]
static extern IntPtr LockResource(IntPtr data);
[DllImport("kernel32.dll")]
static extern int SizeofResource(IntPtr module, IntPtr resource);
[DllImport("kernel32.dll")]
static extern bool FreeLibrary(IntPtr module);
public static string Manifest(string path) {
    var module = LoadLibraryEx(path, IntPtr.Zero, 2); // LOAD_LIBRARY_AS_DATAFILE
    if (module == IntPtr.Zero) throw new InvalidOperationException("Cannot read Kram resources.");
    try {
        var resource = FindResource(module, (IntPtr)1, (IntPtr)24); // RT_MANIFEST
        if (resource == IntPtr.Zero) throw new InvalidOperationException("Missing application manifest.");
        var data = LockResource(LoadResource(module, resource));
        if (data == IntPtr.Zero) throw new InvalidOperationException("Cannot read application manifest.");
        return Marshal.PtrToStringUTF8(data, SizeofResource(module, resource));
    } finally { FreeLibrary(module); }
}
[DllImport("user32.dll", CharSet=CharSet.Unicode)]
static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string name, string title);
[DllImport("user32.dll")]
static extern uint GetWindowThreadProcessId(IntPtr hwnd, out int pid);
[DllImport("user32.dll")]
public static extern IntPtr GetDlgItem(IntPtr hwnd, int id);
[DllImport("user32.dll")]
public static extern bool IsWindowVisible(IntPtr hwnd);
[DllImport("user32.dll", CharSet=CharSet.Unicode)]
static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint msg, IntPtr w, IntPtr l,
                                        uint flags, uint timeout, out IntPtr result);
[DllImport("user32.dll", CharSet=CharSet.Unicode)]
public static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr w, IntPtr l);
public static IntPtr Main(int pid) {
    IntPtr h = IntPtr.Zero;
    while ((h = FindWindowEx(IntPtr.Zero, h, "KramMainWindow", null)) != IntPtr.Zero) {
        int id;
        GetWindowThreadProcessId(h, out id);
        if (id == pid) return h;
    }
    return IntPtr.Zero;
}
public static long Send(IntPtr h, uint msg, long w, long l) {
    IntPtr result;
    if (SendMessageTimeout(h, msg, (IntPtr)w, (IntPtr)l, 2, 100, out result) == IntPtr.Zero) {
        // The list handle can appear while the UI thread is filling rows.
        if (msg == 0x1004) return -1;
        throw new TimeoutException("Kram did not finish list layout.");
    }
    return result.ToInt64();
}
'@
}

if ($Combined) {
    # Shells must wait for commands. Explorer must not create a console before main.
    $reader = [System.Reflection.PortableExecutable.PEReader]::new([IO.File]::OpenRead($exe.Rust))
    try {
        if ($reader.PEHeaders.PEHeader.Subsystem -ne 'WindowsCui') {
            throw 'PowerShell needs the console subsystem to wait for direct commands.'
        }
    } finally { $reader.Dispose() }
    [xml]$manifest = [Bench.KramWindow]::Manifest($exe.Rust)
    $policy = $manifest.assembly.application.windowsSettings.consoleAllocationPolicy
    if ($policy.NamespaceURI -ne 'http://schemas.microsoft.com/SMI/2024/WindowsSettings' -or
        $policy.InnerText -ne 'detached') {
        throw 'Missing detached console allocation policy in the combined EXE.'
    }
}

# Kram reads previews in the background. Return the length of the final text.
# WM_GETTEXTLENGTH passes no pointer to another process.
function Get-PreviewLength([IntPtr] $Preview) {
    $wait = [Diagnostics.Stopwatch]::StartNew()
    do {
        $length = [Bench.KramWindow]::Send($Preview, 0x000E, 0, 0)
        if ($length -ne 'Loading preview...'.Length) { return $length }
        [Threading.Thread]::Sleep(1)
    } while ($wait.ElapsedMilliseconds -lt 1000)
    throw 'Kram did not finish a preview.'
}

function Measure-List([string] $Build, [string] $Launch = 'Archive') {
    $folderView = $Launch -in 'Bare', 'Gui'
    $rowsWanted = if ($folderView) { 1 } else { $expected }
    $combinedApp = $Combined -and $Build -eq 'Rust'
    $p = [Diagnostics.Process]::new()
    $p.StartInfo.FileName = $exe[$Build]
    $p.StartInfo.WorkingDirectory = if ($folderView) { $empty.FullName } else { [IO.Path]::GetTempPath() }
    # Exercise the same shell open operation as double-clicking the portable EXE.
    $p.StartInfo.UseShellExecute = $combinedApp -and $Launch -eq 'Bare'
    $p.StartInfo.WindowStyle = 'Hidden'
    if ($Launch -in 'Gui','GuiArchive') { $p.StartInfo.ArgumentList.Add('gui') }
    if (!$folderView) { $p.StartInfo.ArgumentList.Add($archive) }
    $started = $false
    try {
        $timer = [Diagnostics.Stopwatch]::StartNew()
        $started = $p.Start()
        if (!$started) { throw "Cannot start $Build" }
        # Console-subsystem applications need not support WaitForInputIdle.
        if (!$combinedApp) { $null = $p.WaitForInputIdle(600) }
        # Stay below the delayed update check when it is enabled.
        do {
            if ($p.HasExited -or $timer.ElapsedMilliseconds -gt $timeout) {
                throw "List not ready in $Build ($Launch). Retry with a smaller -Files value."
            }
            $h = [Bench.KramWindow]::Main($p.Id)
            if ($h -ne 0) {
                $list = [Bench.KramWindow]::GetDlgItem($h, 2003)
                if ($list -ne 0 -and [Bench.KramWindow]::Send($list, 0x1004, 0, 0) -eq $rowsWanted) { break }
            }
            [Threading.Thread]::Sleep(3)
        } while ($true)
        $null = [Bench.KramWindow]::Send($h, 5, 0, 1600 -bor (960 -shl 16))
        $timer.Stop()
        $p.Refresh()
        if ($combinedApp) {
            $own = $p.Modules.FileName | Where-Object { $_ -ne $exe[$Build] -and (Split-Path $_) -eq $beside }
            if ($own) { throw "Loaded a Windows library from the program's own folder: $own" }
        }
        $peak = $p.PeakWorkingSet64
        $rows = [Bench.KramWindow]::Send($list, 0x1004, 0, 0)
        if ($rows -ne $rowsWanted -or $peak -le 0) { throw "Invalid row count or peak memory for $Build ($Launch)." }
        if ($combinedApp -and [Bench.KramWindow]::IsWindowVisible($h)) { throw "Unexpected visible window for $Launch." }
        $sortMs = 0
        if ($Sort -and !$folderView) {
            $header = [IntPtr][Bench.KramWindow]::Send($list, 0x101F, 0, 0) # LVM_GETHEADER
            $preview = [Bench.KramWindow]::GetDlgItem($h, 2004)
            if ($header -eq 0 -or $preview -eq 0) { throw "Missing list header or preview for $Build." }
            # Kram selects and previews the first file after sorting. The two ends
            # of the generated archive have different text lengths.
            $ascending = Get-PreviewLength $preview
            if (!$ascending) {
                # Leave enough room for the inspector even at high display scaling.
                $null = [Bench.KramWindow]::Send($h, 5, 0, 4096 -bor (2048 -shl 16))
                $ascending = Get-PreviewLength $preview
            }
            if (!$ascending) { throw "No initial file preview for $Build." }
            $point = 24 -bor (8 -shl 16)
            $elapsed = [Diagnostics.Stopwatch]::StartNew()
            $clicks = [Diagnostics.Stopwatch]::new()
            foreach ($click in 1..4) {
                if ($p.HasExited -or $timer.ElapsedMilliseconds + $elapsed.ElapsedMilliseconds -ge $timeout) {
                    throw "Sorting timed out in $Build. Retry with a smaller -Files value."
                }
                $clicks.Start()
                $null = [Bench.KramWindow]::Send($header, 0x0201, 1, $point) # WM_LBUTTONDOWN
                $null = [Bench.KramWindow]::Send($header, 0x0202, 0, $point) # WM_LBUTTONUP
                $clicks.Stop()
                $length = Get-PreviewLength $preview
                if ($click -eq 1) { $descending = $length }
                $wanted = if ($click % 2) { $descending } else { $ascending }
                if (!$descending -or $descending -eq $ascending -or $length -ne $wanted -or
                    [Bench.KramWindow]::Send($list, 0x1004, 0, 0) -ne $expected) {
                    throw "Name click $click did not toggle the archive order in $Build."
                }
            }
            $sortMs = $clicks.Elapsed.TotalMilliseconds / 4
        }
        if (![Bench.KramWindow]::PostMessage($h, 0x10, 0, 0) -or !$p.WaitForExit(1000) -or $p.ExitCode) {
            throw "$Build did not close normally."
        }
        [pscustomobject]@{ Ms = $timer.Elapsed.TotalMilliseconds; MiB = $peak / 1MB; SortMs = $sortMs }
    } finally {
        if ($started -and !$p.HasExited) { $p.Kill(); $p.WaitForExit() }
        $p.Dispose()
    }
}

function Get-Median([double[]] $Values) {
    [Array]::Sort($Values)
    $mid = $Values.Count -shr 1
    if ($Values.Count % 2) { $Values[$mid] } else { ($Values[$mid-1] + $Values[$mid]) / 2 }
}

if ($OpenArchive) {
    $archive = (Resolve-Path -LiteralPath $OpenArchive).ProviderPath
    $expected = $ExpectedRows
    $null = Measure-List Rust
    Write-Host "ok  opened $archive with $expected rows"
    return
}

$archive = Join-Path ([IO.Path]::GetTempPath()) ("kram-list-" + [guid]::NewGuid().ToString('N') + '.zip')
$expected = 2 # The parent row and the docs folder
$file = [IO.File]::Open($archive, 'CreateNew', 'Write', 'None')
try {
    $zip = [IO.Compression.ZipArchive]::new($file, 'Create', $true)
    try {
        for ($i = 0; $i -lt $Files; $i++) {
            $name = if ($i % 333) { 'Item' } else { 'Åben' }
            if ($i % 99) { $expected++ } else { $name = "docs/$name" }
            $entry = $zip.CreateEntry(('{0}-{1:D5}.txt' -f $name, $i), 'NoCompression')
            $stream = $entry.Open()
            try {
                $content = if ($Sort -and $i -eq 1) { 'First' } else { "Content $i`n" * (1 + $i % 103) }
                $bytes = [Text.Encoding]::UTF8.GetBytes($content)
                $stream.Write($bytes, 0, $bytes.Length)
            } finally { $stream.Dispose() }
        }
    } finally { $zip.Dispose() }
    $file.Dispose()
    if ($Combined) {
        # Windows' libraries must come from its system folder. Test a copy of the program that
        # has some of them beside it: one it imports, one it opens, one that Windows opens later.
        $beside = [IO.Directory]::CreateTempSubdirectory('kram-beside-').FullName
        foreach ($name in 'msimg32', 'dwmapi', 'windowscodecs') {
            Copy-Item -LiteralPath "$env:SystemRoot\System32\$name.dll" -Destination $beside
        }
        Copy-Item -LiteralPath $exe.Rust -Destination "$beside\kram.exe"
        $exe.Rust = "$beside\kram.exe"
        # A new empty working directory has only the parent row. Do not
        # browse or preview any of the user's files on bare launches.
        $empty = [IO.Directory]::CreateTempSubdirectory('kram-empty-')
        try {
            foreach ($launch in 'Bare','Gui','GuiArchive') {
                $null = Measure-List Rust $launch
            }
        } finally { $empty.Delete() }
        # Open the same directory tree as an ISO, outside the ZIP timings.
        $zipPath = $archive
        $archive = Join-Path $beside 'desktop.iso'
        try {
            & $exe.Rust convert $zipPath $archive | Out-Null
            if ($LASTEXITCODE) { throw 'Could not prepare the desktop ISO fixture.' }
            $null = Measure-List Rust
        } finally { $archive = $zipPath }
    }
    $samples = @{ C = @(); Rust = @() }
    $builds = if ($Baseline) { 'C', 'Rust' } else { 'Rust' }
    foreach ($iteration in 0..$Runs) {
        $order = if ($Baseline -and !($iteration % 2)) { 'Rust', 'C' } else { $builds }
        foreach ($key in $order) {
            $measurement = Measure-List $key
            if ($iteration) { $samples[$key] += $measurement }
        }
    }
    foreach ($key in $builds) {
        $result = [ordered]@{
            Build = $key; Rows = $expected; Runs = $Runs
            MedianMs = [math]::Round((Get-Median $samples[$key].Ms), 2)
            MedianPeakMiB = [math]::Round((Get-Median $samples[$key].MiB), 2)
        }
        if ($Sort) { $result.MedianSortMs = [math]::Round((Get-Median $samples[$key].SortMs), 2) }
        [pscustomobject]$result
    }
} finally {
    $file.Dispose()
    Remove-Item -LiteralPath $archive -Force
    if ($Combined) { Remove-Item -LiteralPath $beside -Recurse -Force }
}
