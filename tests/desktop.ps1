#requires -Version 7.4
# Compare startup through list layout. No screenshot or first-paint timing.
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $Baseline,
    [string] $Candidate = (Join-Path (Split-Path $PSScriptRoot) 'kramgui.exe'),
    [ValidateRange(100, 25000)] [int] $Files = 25000,
    [ValidateRange(1, 100)] [int] $Runs = 10
)
$ErrorActionPreference = 'Stop'
if (!$IsWindows -or ![Environment]::Is64BitProcess) { throw 'Use 64-bit PowerShell on Windows.' }
$exe = @{
    C = (Resolve-Path -LiteralPath $Baseline).ProviderPath
    Rust = (Resolve-Path -LiteralPath $Candidate).ProviderPath
}
if ($exe.C -eq $exe.Rust) { throw 'Select two different builds.' }

# Both versions use the same preferences. Do not change them for the test.
$updates = [Microsoft.Win32.Registry]::GetValue('HKEY_CURRENT_USER\Software\KRAM', 'AutoUpdate', 1)
$timeout = if ($null -ne $updates -and $updates -eq 0) { 30000 } else { 850 }

# Look up a hidden top-level window by both class and child process ID.
if (!('Bench.KramWindow' -as [type])) {
    Add-Type -Namespace Bench -Name KramWindow -MemberDefinition @'
[DllImport("user32.dll", CharSet=CharSet.Unicode)]
static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string name, string title);
[DllImport("user32.dll")]
static extern uint GetWindowThreadProcessId(IntPtr hwnd, out int pid);
[DllImport("user32.dll")]
public static extern IntPtr GetDlgItem(IntPtr hwnd, int id);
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

function Measure-List([string] $Build) {
    $p = [Diagnostics.Process]::new()
    $p.StartInfo.FileName = $exe[$Build]
    $p.StartInfo.WorkingDirectory = [IO.Path]::GetTempPath()
    $p.StartInfo.UseShellExecute = $false
    $p.StartInfo.WindowStyle = 'Hidden'
    $p.StartInfo.ArgumentList.Add($archive)
    $started = $false
    try {
        $timer = [Diagnostics.Stopwatch]::StartNew()
        $started = $p.Start()
        if (!$started) { throw "Cannot start $Build" }
        $null = $p.WaitForInputIdle(600)
        # Stay below the delayed update check when it is enabled.
        do {
            if ($p.HasExited -or $timer.ElapsedMilliseconds -gt $timeout) {
                throw "List not ready in $Build. Retry with a smaller -Files value."
            }
            $h = [Bench.KramWindow]::Main($p.Id)
            if ($h -ne 0) {
                $list = [Bench.KramWindow]::GetDlgItem($h, 2003)
                if ($list -ne 0 -and [Bench.KramWindow]::Send($list, 0x1004, 0, 0) -eq $expected) { break }
            }
            [Threading.Thread]::Sleep(3)
        } while ($true)
        $null = [Bench.KramWindow]::Send($h, 5, 0, 1600 -bor (960 -shl 16))
        $timer.Stop()
        $p.Refresh()
        $peak = $p.PeakWorkingSet64
        $rows = [Bench.KramWindow]::Send($list, 0x1004, 0, 0)
        if ($rows -ne $expected -or $peak -le 0) { throw "Invalid row count or peak memory for $Build." }
        if (![Bench.KramWindow]::PostMessage($h, 0x10, 0, 0) -or !$p.WaitForExit(1000) -or $p.ExitCode) {
            throw "$Build did not close normally."
        }
        [pscustomobject]@{ Ms = $timer.Elapsed.TotalMilliseconds; MiB = $peak / 1MB }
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
                $bytes = [Text.Encoding]::UTF8.GetBytes("Content $i`n" * (1 + $i % 103))
                $stream.Write($bytes, 0, $bytes.Length)
            } finally { $stream.Dispose() }
        }
    } finally { $zip.Dispose() }
    $file.Dispose()
    $samples = @{ C = @(); Rust = @() }
    foreach ($iteration in 0..$Runs) {
        $order = if ($iteration % 2) { 'C', 'Rust' } else { 'Rust', 'C' }
        foreach ($key in $order) {
            $measurement = Measure-List $key
            if ($iteration) { $samples[$key] += $measurement }
        }
    }
    foreach ($key in 'C', 'Rust') {
        [pscustomobject]@{
            Build = $key; Rows = $expected; Runs = $Runs
            MedianMs = [math]::Round((Get-Median $samples[$key].Ms), 2)
            MedianPeakMiB = [math]::Round((Get-Median $samples[$key].MiB), 2)
        }
    }
} finally {
    $file.Dispose()
    Remove-Item -LiteralPath $archive -Force
}
