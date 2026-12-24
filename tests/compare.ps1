#requires -Version 7
# Windows end-to-end comparison. All archives and restored files go under TEMP.
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $Baseline,
    [Parameter(Mandatory)] [string] $InputPath,
    [string] $Candidate = (Join-Path (Split-Path $PSScriptRoot) 'kram.exe'),
    [ValidateSet('fast', 'balanced', 'max', 'neural')] [string] $Mode = 'balanced',
    [ValidateSet('krm', 'zip', 'rar', 'arj')] [string] $Format = 'krm',
    [ValidateRange(1, 100)] [int] $Runs = 6,
    [switch] $PackOnly,
    [switch] $AsObject,
    [switch] $Strict
)

$ErrorActionPreference = 'Stop'
if (!$IsWindows -or ![Environment]::Is64BitProcess) { throw 'Use 64-bit PowerShell on Windows.' }
if ($Mode -eq 'neural' -and $Format -ne 'krm') { throw 'Select krm for neural compression.' }
$source = [IO.Path]::TrimEndingDirectorySeparator((Resolve-Path -LiteralPath $InputPath).ProviderPath)
$exe = @{
    C = (Resolve-Path -LiteralPath $Baseline).ProviderPath
    Rust = (Resolve-Path -LiteralPath $Candidate).ProviderPath
}
if ($exe.C -eq $exe.Rust) { throw 'The two builds must have distinct locations.' }
foreach ($path in $exe.Values) {
    if (![IO.File]::Exists($path)) { throw "Missing program $path" }
}
$temp = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$root = Join-Path $temp ("kram-compare-" + [guid]::NewGuid().ToString('N'))
$out = Join-Path $root 'restore'
# ARJ records the output filename in its header. Use the same basename
# for both builds, including the warm-up and cross-version checks.
$archives = @{ C = "$root\C\output.$Format"; Rust = "$root\Rust\output.$Format" }
$prefix = $source
if (![IO.Path]::EndsInDirectorySeparator($prefix)) { $prefix += '\' }
if ($root.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) {
    throw "Choose a TEMP folder outside $source"
}
if (!('Bench.KramProcessCounters' -as [type])) {
    # The 64-bit PROCESS_MEMORY_COUNTERS structure contains two high-water marks.
    Add-Type -Name KramProcessCounters -Namespace Bench -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("kernel32.dll", SetLastError=true)]
public static extern bool K32GetProcessMemoryInfo(
    System.IntPtr handle, [System.Runtime.InteropServices.In, System.Runtime.InteropServices.Out] byte[] counters, uint size);
'@
}

function Invoke-Measured([string] $Build, [string[]] $Arguments) {
    $p = [Diagnostics.Process]::new()
    try {
        $p.StartInfo.FileName = $exe[$Build]
        $p.StartInfo.WorkingDirectory = $root
        $p.StartInfo.UseShellExecute = $false
        $p.StartInfo.CreateNoWindow = $true
        $p.StartInfo.RedirectStandardOutput = $true
        $p.StartInfo.RedirectStandardError = $true
        foreach ($arg in $Arguments) { $p.StartInfo.ArgumentList.Add($arg) }
        $memory = [byte[]]::new(72)
        $memory[0] = 72
        $peakWorking = $peakCommit = 0L
        if (!$p.Start()) { throw "Cannot start $Build" }
        $handle = $p.Handle
        $stdout = $p.StandardOutput.ReadToEndAsync()
        $stderr = $p.StandardError.ReadToEndAsync()
        # Also sample while running in case the OS releases counters at exit.
        do {
            $done = $p.WaitForExit(5)
            if ([Bench.KramProcessCounters]::K32GetProcessMemoryInfo($handle, $memory, 72)) {
                $peakWorking = [Math]::Max($peakWorking, [BitConverter]::ToInt64($memory, 8))
                $peakCommit = [Math]::Max($peakCommit, [BitConverter]::ToInt64($memory, 64))
            }
        } until ($done)
        $text = $stdout.GetAwaiter().GetResult() + $stderr.GetAwaiter().GetResult()
        if ($p.ExitCode -ne 0) { throw "$Build exited $($p.ExitCode) for $Arguments. $text" }
        if (!$peakWorking -or !$peakCommit) { throw "No process memory counters for $Build $Arguments" }
        $ms = ($p.ExitTime.ToUniversalTime() - $p.StartTime.ToUniversalTime()).TotalMilliseconds
        if ($ms -le 0) { throw 'Timing resolution too low. Use a larger input.' }
        [pscustomobject]@{
            Ms = $ms
            PeakWorkingSet = $peakWorking
            PeakCommit = $peakCommit
            Text = $text
        }
    } finally {
        $p.Dispose()
    }
}

function Get-Listing([string] $Path) {
    $base = if ([IO.File]::Exists($Path)) { Split-Path $Path } else { $Path }
    [string[]] $files = foreach ($file in Get-ChildItem -LiteralPath $Path -Recurse -File -Force) {
        $name = [IO.Path]::GetRelativePath($base, $file.FullName)
        $hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
        "$name|$($file.Length)|$hash"
    }
    if (!$files) { throw "No files in $Path" }
    [Array]::Sort($files, [StringComparer]::Ordinal)
    $files
}

function Get-Median([double[]] $Values) {
    [Array]::Sort($Values)
    $mid = $Values.Count -shr 1
    if ($Values.Count % 2) { $Values[$mid] } else { ($Values[$mid-1] + $Values[$mid]) / 2 }
}

function Remove-Restored {
    $actual = (Resolve-Path -LiteralPath $out).ProviderPath
    if ($actual -ne $out -or (Split-Path $actual) -ne $root) { throw "Unexpected path $actual" }
    Remove-Item -LiteralPath $actual -Force -Recurse
}

function Test-CrossRead([string] $Writer, [string] $Reader) {
    $archive = $archives[$Writer]
    if ($Mode -eq 'neural') {
        $listing = Invoke-Measured $Reader @('info', $archive)
        if ($listing.Text -notmatch 'NeuralGPU') { throw "$Writer did not use the GPU for $source" }
    }
    $null = Invoke-Measured $Reader @('verify', $archive)
    $null = Invoke-Measured $Reader @('unpack', $archive, $out)
    $actual = @(Get-Listing $out)
    if ($actual.Count -ne $expected.Count) { throw "$Reader recovered $($actual.Count) of $($expected.Count) files" }
    for ($i = 0; $i -lt $expected.Count; $i++) {
        if (![string]::Equals($actual[$i], $expected[$i], [StringComparison]::Ordinal)) {
            throw "$Reader read a different file from $Writer. Expected $($expected[$i]), got $($actual[$i])"
        }
    }
    Remove-Restored
}

function Get-Summary($Samples) {
    [pscustomobject]@{
        MedianMs = Get-Median $Samples.Ms
        MedianPeakWorkingSet = Get-Median $Samples.PeakWorkingSet
        MedianPeakCommit = Get-Median $Samples.PeakCommit
        MaxPeakWorkingSet = ($Samples.PeakWorkingSet | Measure-Object -Maximum).Maximum
        MaxPeakCommit = ($Samples.PeakCommit | Measure-Object -Maximum).Maximum
        Runs = $Samples
    }
}

function Measure-Operation([string] $Op) {
    $samples = @{ C = @(); Rust = @() }
    foreach ($run in 0..$Runs) {
        $order = if ($run % 2) { 'C', 'Rust' } else { 'Rust', 'C' }
        foreach ($build in $order) {
            $archive = $archives[$build]
            if ($Op -eq 'pack') {
                if ([IO.File]::Exists($archive)) { Remove-Item -LiteralPath $archive }
                $cmd = @('pack', $source, $archive, '--mode', $Mode)
            } else {
                # Keep the reader comparison independent of encoder differences.
                $cmd = @($Op, $archives.C)
                if ($Op -eq 'unpack') { $cmd += $out }
            }
            $sample = Invoke-Measured $build $cmd
            if ($Op -eq 'unpack') { Remove-Restored }
            if ($run) {
                $samples[$build] += [pscustomobject]@{
                    Ms = $sample.Ms
                    PeakWorkingSet = $sample.PeakWorkingSet
                    PeakCommit = $sample.PeakCommit
                    ArchiveBytes = (Get-Item -LiteralPath $cmd[1 + [int]($Op -eq 'pack')]).Length
                }
            }
        }
    }
    $a = Get-Summary $samples.C
    $b = Get-Summary $samples.Rust
    [pscustomobject]@{
        Op = $Op
        C = $a
        Rust = $b
        Speedup = $a.MedianMs / $b.MedianMs
        WorkingSetRatio = $b.MedianPeakWorkingSet / $a.MedianPeakWorkingSet
        CommitRatio = $b.MedianPeakCommit / $a.MedianPeakCommit
    }
}

$inputBytes = (Get-ChildItem -LiteralPath $source -Recurse -Force -File | Measure-Object Length -Sum).Sum
if ([IO.DriveInfo]::new($root).AvailableFreeSpace -lt 4 * $inputBytes + 128MB) {
    throw "Not enough space in $temp for the test"
}
$expected = @(Get-Listing $source)
$sizes = foreach ($name in 'kram.exe', 'kramgui.exe', 'KramShellExt.dll', 'KramEngine.dll') {
    $a = if ($name -eq 'kram.exe') { $exe.C } else { Join-Path (Split-Path $exe.C) $name }
    $b = if ($name -eq 'kram.exe') { $exe.Rust } else { Join-Path (Split-Path $exe.Rust) $name }
    $hasA = [IO.File]::Exists($a)
    $hasB = [IO.File]::Exists($b)
    # Count each build's full set, even when one EXE serves both roles.
    if ($hasA -or $hasB) {
        [pscustomobject]@{
            Name = $name
            C = if ($hasA) { (Get-Item -LiteralPath $a).Length } else { 0 }
            Rust = if ($hasB) { (Get-Item -LiteralPath $b).Length } else { 0 }
        }
    }
}
$total = [pscustomobject]@{
    Name = 'Total'
    C = ($sizes | Measure-Object C -Sum).Sum
    Rust = ($sizes | Measure-Object Rust -Sum).Sum
}
$null = New-Item -Path $root -ItemType Directory
try {
    foreach ($path in $archives.Values) { $null = [IO.Directory]::CreateDirectory((Split-Path $path)) }
    $measurements = @(Measure-Operation 'pack')
    Test-CrossRead 'C' 'Rust'
    Test-CrossRead 'Rust' 'C'
    $identical = (Get-FileHash -LiteralPath $archives.C).Hash -eq (Get-FileHash -LiteralPath $archives.Rust).Hash
    if (!$PackOnly) {
        $measurements += Measure-Operation 'verify'
        $measurements += Measure-Operation 'unpack'
    }
    # A combined app replaces two executables. Compare the total instead
    # of treating its desktop code as growth in the CLI.
    $differentLayout = $sizes | Where-Object { $_.Name -eq 'kramgui.exe' -and (!$_.C -or !$_.Rust) }
    $passed = $total.Rust -le $total.C -and !($sizes | Where-Object {
        $_.C -gt 0 -and $_.Rust -gt $_.C -and
            !($differentLayout -and $_.Name -in 'kram.exe', 'kramgui.exe')
    }) -and !($measurements | Where-Object {
        $_.Speedup -lt 1 -or $_.WorkingSetRatio -gt 1 -or $_.CommitRatio -gt 1
    })
    $report = [pscustomobject]@{
        Source = $source; FileCount = $expected.Count; InputBytes = $inputBytes
        Format = $Format; Mode = $Mode; Runs = $Runs
        Binaries = @($sizes); TotalBytes = $total; CPath = $exe.C; RustPath = $exe.Rust
        CrossRead = $true; IdenticalArchives = $identical
        Results = $measurements; Passed = $passed
    }
    if ($AsObject) {
        $report
    } else {
        Write-Output "$($expected.Count) files, $inputBytes bytes, $Format $Mode, $Runs runs per build"
        Write-Output "Both builds read each other's archives and matched all original hashes."
        $cBytes = (Get-Item -LiteralPath $archives.C).Length
        $rustBytes = (Get-Item -LiteralPath $archives.Rust).Length
        Write-Output "Baseline wrote $cBytes bytes and candidate wrote $rustBytes bytes. Identical archives = $identical"
        @($sizes) + $total | Format-Table Name, @{Name='Baseline'; Expression={$_.C}},
            @{Name='Candidate'; Expression={$_.Rust}}, @{Name='Bytes saved'; Expression={ $_.C - $_.Rust }}
        $measurements | ForEach-Object {
            [pscustomobject]@{
                Operation = $_.Op
                'Base ms' = [math]::Round($_.C.MedianMs, 2)
                'New ms' = [math]::Round($_.Rust.MedianMs, 2)
                'Speedup' = [math]::Round($_.Speedup, 3)
                'Base RAM MiB' = [math]::Round($_.C.MedianPeakWorkingSet / 1MB, 2)
                'New RAM MiB' = [math]::Round($_.Rust.MedianPeakWorkingSet / 1MB, 2)
                'Base commit MiB' = [math]::Round($_.C.MedianPeakCommit / 1MB, 2)
                'New commit MiB' = [math]::Round($_.Rust.MedianPeakCommit / 1MB, 2)
            }
        } | Format-Table -AutoSize
        Write-Output 'Times and peak memory are medians. A speedup above 1 means the candidate finished faster.'
        Write-Output "All measured medians, program sizes and total bytes at or below baseline = $passed"
    }
    if ($Strict -and !$passed) { throw 'At least one median time, median memory peak or binary size exceeded the baseline.' }
} finally {
    $resolved = (Resolve-Path -LiteralPath $root).ProviderPath
    if ($root -eq $resolved -and (Split-Path $resolved -Leaf) -match '^kram-compare-[0-9a-f]{32}$') {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
