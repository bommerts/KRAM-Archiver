# Run from PowerShell 7 after building. -Large also writes and checks a 4 GiB file.
param([switch]$Large, [switch]$Neural)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$exe = Join-Path (Split-Path $PSScriptRoot) $(if ($IsWindows) { 'kram.exe' } else { 'kram' })
$temp = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$root = Join-Path $temp ("kram-test-" + [guid]::NewGuid().ToString('N'))
$src = Join-Path $root 'source'

function Invoke-KramTest([string[]]$Arguments, [int]$Expected = 0) {
    # A direct call must wait and replace the previous command's exit code.
    $global:LASTEXITCODE = -1
    $result = & $exe @Arguments 2>&1
    if ($LASTEXITCODE -ne $Expected) {
        throw "Unexpected exit $LASTEXITCODE for $Arguments. $result"
    }
    $result -join "`n"
}

function Assert-SameFile($First, $Second) {
    if ((Get-FileHash -LiteralPath $First).Hash -ne (Get-FileHash -LiteralPath $Second).Hash) {
        throw "Content mismatch for $First and $Second"
    }
}

# Stop a run that hangs or repeats its work instead of holding up the suite.
function Invoke-KramTimed([string[]]$Arguments, [int]$Expected = 0, [int]$Seconds = 30) {
    $start = [Diagnostics.ProcessStartInfo]::new($exe)
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardOutput = $start.RedirectStandardError = $true
    foreach ($item in $Arguments) { $start.ArgumentList.Add($item) }
    $process = [Diagnostics.Process]::Start($start)
    try {
        $output = $process.StandardOutput.ReadToEndAsync()
        $errors = $process.StandardError.ReadToEndAsync()
        if (!$process.WaitForExit($Seconds * 1000)) {
            $process.Kill()
            [void]$process.WaitForExit(5000)
            throw "Timed out after $Seconds seconds: $Arguments"
        }
        if ($process.ExitCode -ne $Expected) {
            throw "Unexpected exit $($process.ExitCode) for $Arguments. $($output.Result) $($errors.Result)"
        }
    } finally { $process.Dispose() }
}

function Assert-RejectedBlocks($Archive, $Destination) {
    $null = Invoke-KramTest @('verify', $Archive) 1
    # A failed decoder must release workers waiting for their turn to write.
    Invoke-KramTimed @('unpack', $Archive, $Destination) 1
    if (Get-ChildItem -LiteralPath $Destination -File -Force -ErrorAction SilentlyContinue) {
        throw "Damaged archive left output behind in $Destination"
    }
}

# A locked byte fails a read the way a lost share does. The message must not
# blame the archive.
function Assert-ReadError($Archive, [long]$At) {
    $holder = [IO.File]::Open($Archive, 'Open', 'Read', 'ReadWrite')
    try {
        $holder.Lock($At, 1)
        $message = Invoke-KramTest @('verify', $Archive) 1
    } finally { $holder.Dispose() }
    if ($message -notmatch 'cannot read \w+ archive' -or $message -match 'invalid') {
        throw "Expected a read error at $At in $Archive. $message"
    }
}

New-Item -ItemType Directory -Path $root | Out-Null
try {
    New-Item -ItemType Directory -Path "$src/sub" | Out-Null
    [IO.File]::WriteAllBytes("$src/empty", [byte[]]@())
    [IO.File]::WriteAllText("$src/sub/quotes.xml", '<data>' + ('<item size=''12"'' value="Joe''s"/>' * 60) + '</data>')
    $unicode = ('本' * 90) + '-Łódź-🎵.txt'
    if (!$IsWindows) { $unicode = '本-Łódź-🎵.txt' }
    [IO.File]::WriteAllText("$src/$unicode", 'UTF-8')
    # RGB fixture with scanlines split across two IDAT chunks.
    [IO.File]::WriteAllBytes("$src/pixels.png", [Convert]::FromBase64String('iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAZElEQVR4nO3PA0IeAACA0T/btm3b5pbtFpdtG8tctm1drSN0ge/d4AkEQsIiomLiEpJS0jKycvIKikrKKqpq6hqaWto6unr6BoZGxiamZuYWllbWNrZ29g6OTs4urm7uHp5e3j6+fv4BfbXPkQAAAL5JREFUgUHBIaFh4RGRUdExsXHxv34nJCYlp6SmpWdkZmXn5OblFxQWFf8pKS0rr6j8W1VdU1tX39DY1NzS2tbe0dnV3dPb1z8wODQ8Mjo2PjE5Nf1vZnZufmFxaXlldW39/8bm1vbO7t7+weHR8cnp2fnF5dX1ze3d/cPj0/PL69v7x+eXgAABAgQIECBAgAABAgQIECBAgAABAgQIECBAgAABAgQIECBAgAABAgQIECBAgAABAgQIECDwU+AbY8rpANhwGpUAAAAASUVORK5CYII='))
    foreach ($ext in 'kram','zip','rar','arj','iso') {
        $archive = "$root/sample.$ext"
        $dest = "$root/out-$ext"
        Invoke-KramTest @('pack', $src, $archive, '--mode', 'balanced')
        Invoke-KramTest @('verify', $archive)
        $info = Invoke-KramTest @('info', $archive)
        if ($ext -eq 'kram' -and ($info -notmatch 'PixelResiduals' -or $info -notmatch 'XmlMarkup')) {
            throw "Expected PNG and XML transforms. $info"
        }
        Invoke-KramTest @('unpack', $archive, $dest)
        foreach ($name in 'empty','sub/quotes.xml','pixels.png',$unicode) {
            Assert-SameFile "$src/$name" "$dest/$name"
        }
        $original = (Get-FileHash $archive).Hash
        $null = Invoke-KramTest @('pack', "$src/empty", $archive) 1
        if ((Get-FileHash $archive).Hash -ne $original) { throw "Replaced archive $ext" }
        [IO.File]::WriteAllText("$dest/empty", 'keep')
        $null = Invoke-KramTest @('unpack', $archive, $dest) 1
        if ([IO.File]::ReadAllText("$dest/empty") -ne 'keep') { throw "Replaced output $ext" }

        $data = [IO.File]::ReadAllBytes($archive)
        $short = "$root/short.$ext"
        [IO.File]::WriteAllBytes($short, $data[0..($data.Length-2)])
        $message = Invoke-KramTest @('verify', $short) 1
        if ($message -notmatch 'invalid') { throw "Expected a damaged $ext archive. $message" }
    }

    # Check real disc descriptors, conversion in both directions and detection
    # without a .iso suffix. Data damage must fail before publishing the file.
    $image = [IO.File]::ReadAllBytes("$root/sample.iso")
    if ([Text.Encoding]::ASCII.GetString($image, 32769, 5) -ne 'CD001' -or
        [Text.Encoding]::ASCII.GetString($image, 17 * 2048 + 88, 3) -ne '%/E') {
        throw 'Expected ISO 9660 and Joliet descriptors.'
    }
    $null = Invoke-KramTest @('convert', "$root/sample.zip", "$root/converted.disc", '--format', 'iso')
    $null = Invoke-KramTest @('convert', "$root/converted.disc", "$root/from-iso.zip")
    $null = Invoke-KramTest @('unpack', "$root/from-iso.zip", "$root/from-iso")
    foreach ($name in 'empty','sub/quotes.xml','pixels.png',$unicode) {
        Assert-SameFile "$src/$name" "$root/from-iso/$name"
    }
    $at = [Text.Encoding]::ASCII.GetString($image).IndexOf('<data>', [StringComparison]::Ordinal)
    if ($at -lt 0) { throw 'Expected uncompressed ISO file data.' }
    $image[$at] = $image[$at] -bxor 1
    [IO.File]::WriteAllBytes("$root/damaged.iso", $image)
    $null = Invoke-KramTest @('verify', "$root/damaged.iso") 1
    $null = Invoke-KramTest @('unpack', "$root/damaged.iso", "$root/failed-iso") 1
    if (Test-Path -LiteralPath "$root/failed-iso/sub/quotes.xml") { throw 'Published a damaged ISO file.' }

    # One archive prints one line, as before. With several, each result has a
    # name, a failure does not stop the rest, and only full success returns 0.
    $text = Invoke-KramTest @('verify', "$root/sample.zip")
    if ($text -notmatch '^Verified ZIP 4/4 files \(\d+\.\d\d MB\) in \d+\.\d\ds \(\d+\.\d MB/s\)$') {
        throw "The output for one archive has changed: $text"
    }
    $all = foreach ($ext in 'kram','zip','rar','arj','iso') { "$root/sample.$ext" }
    $text = Invoke-KramTest (@('verify') + $all)
    $list = Invoke-KramTest (@('info') + $all)
    foreach ($archive in $all) {
        if (!$text.Contains("Verified ${archive}: 4/4 files") -or !$list.Contains(" Archive: $archive (")) {
            throw "Skipped $archive. $text $list"
        }
    }
    if (!$text.EndsWith('Verified 5 of 5 archives, 0 failed') -or !$list.EndsWith('Listed 5 of 5 archives, 0 failed')) {
        throw "Wrong summary. $text $list"
    }
    $data = [IO.File]::ReadAllBytes("$root/sample.arj")
    $middle = $data.Length -shr 1
    $data[$middle] = $data[$middle] -bxor 85
    [IO.File]::WriteAllBytes("$root/damaged.arj", $data)
    $text = Invoke-KramTest @('verify', "$root/short.zip", "$root/sample.zip", "$root/damaged.arj", "$root/sample.rar") 1
    foreach ($result in "FAILED $root/short.zip", "Verified $root/sample.zip: 4/4", "FAILED $root/damaged.arj",
                        "Verified $root/sample.rar: 4/4", 'Verified 2 of 4 archives, 2 failed') {
        if (!$text.Contains($result)) { throw "Expected '$result' in: $text" }
    }

    # Each archive gets its own new folder. One with a name that is already
    # taken must fail, and a broken archive must not leave an empty folder.
    $several = "$root/several/new"
    Copy-Item -LiteralPath "$root/sample.arj" -Destination "$root/other.name.arj"
    $text = Invoke-KramTest @('unpack', "$root/sample.zip", "$root/short.zip", "$root/sample.rar", "$root/other.name.arj", $several) 1
    if ($text -notmatch 'folder already exists.*/new/sample' -or !$text.EndsWith('Unpacked 2 of 4 archives, 2 failed')) {
        throw "Expected a clash between two names. $text"
    }
    if (((Get-ChildItem -LiteralPath $several).Name | Sort-Object) -join ' ' -ne 'other.name sample') { throw 'Wrong folders' }
    foreach ($folder in 'sample','other.name') {
        foreach ($name in 'empty','sub/quotes.xml','pixels.png',$unicode) {
            Assert-SameFile "$src/$name" "$several/$folder/$name"
        }
    }
    [IO.File]::WriteAllText("$several/sample/empty", 'keep')
    Remove-Item -LiteralPath "$several/sample/pixels.png"
    $null = Invoke-KramTest @('unpack', "$root/sample.zip", "$root/other.name.arj", $several) 1
    if ([IO.File]::ReadAllText("$several/sample/empty") -ne 'keep' -or (Test-Path "$several/sample/pixels.png")) {
        throw 'Added files to a folder that already existed'
    }

    if ($IsWindows) {
        # Windows shells pass patterns on. Short names must not widen them.
        $set = "$root/set"
        [void][IO.Directory]::CreateDirectory("$set/folder.zip")
        foreach ($name in 'b.zip','A.ZIP') { Copy-Item -LiteralPath "$root/sample.zip" -Destination "$set/$name" }
        [IO.File]::WriteAllText("$set/other-format.zipx", 'not an archive')
        $text = Invoke-KramTest @('verify', "$set/*.zip")
        if ($text -notmatch '(?s)/A\.ZIP: 4/4.*/b\.zip: 4/4.*Verified 2 of 2 archives, 0 failed$') { throw "Wrong files: $text" }
        $text = Invoke-KramTest @('verify', "$set/*.rar", "$set/?.zip") 1
        if ($text -notmatch '(?s)no files found.*/\*\.rar.*Verified 2 of 3 archives, 1 failed$') { throw "Expected no match: $text" }
        $null = Invoke-KramTest @('verify', "$set/*.rar") 1
        # A pattern that finds one archive works like its name.
        Invoke-KramTest @('unpack', "$set/b*.zip", "$set/out")
        Assert-SameFile "$src/pixels.png" "$set/out/pixels.png"
    }

    # Refuse what has no meaning, before doing any work.
    foreach ($extra in @('pack', $src, "$root/extra.krm", "$root/second.krm"),
                       @('convert', "$root/sample.zip", "$root/extra.krm", "$root/second.krm"),
                       @('pack', $src, "$root/extra.krm", '--unknown'), @('verify', "$root/sample.zip", '-short.zip')) {
        if ((Invoke-KramTest $extra 1) -notmatch 'unexpected argument: ' -or (Test-Path "$root/extra.krm")) {
            throw "Ignored an extra argument: $extra"
        }
    }

    # A partial final group exercises the interleaved directory writers.
    # Include both stored and compressed entries near block boundaries.
    $mixed = Join-Path $root 'mixed-entries'
    $random = [Random]::new(1758)
    $lengths = @(0, 1, 2, 3, 7, 15, 16, 17, 63, 64, 65, 16383, 16384, 16385,
                 65535, 65536, 65537, 262143, 262144, 262145)
    $paths = foreach ($i in 0..68) {
        $name = "dir-$($i % 9)/entry-$i.dat"
        $path = Join-Path $mixed $name
        [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($path))
        $buf = [byte[]]::new($lengths[$i % $lengths.Count])
        if ($i -lt $lengths.Count) {
            $random.NextBytes($buf)
        } elseif ($buf.Length) {
            $buf[0] = $i
            $buf[-1] = 255 - $i
        }
        [IO.File]::WriteAllBytes($path, $buf)
        $name
    }
    foreach ($ext in 'krm','zip','rar','arj') {
        foreach ($mode in 'fast','balanced') {
            $archive = "$root/mixed-$mode.$ext"
            $dest = "$root/mixed-$mode-$ext"
            Invoke-KramTest @('pack', $mixed, $archive, '--mode', $mode)
            Invoke-KramTest @('verify', $archive)
            Invoke-KramTest @('unpack', $archive, $dest)
            if (@(Get-ChildItem -LiteralPath $dest -File -Recurse).Count -ne $paths.Count) {
                throw "Wrong file count for mixed $mode $ext extraction"
            }
            foreach ($name in $paths) {
                Assert-SameFile (Join-Path $mixed $name) (Join-Path $dest $name)
            }
        }
        if ($IsWindows) {
            foreach ($at in 0, ((Get-Item $archive).Length -shr 1)) { Assert-ReadError $archive $at }
        }
    }
    $message = Invoke-KramTest @('verify', "$root/missing.zip") 1
    if ($message -notmatch 'cannot read') { throw "Expected a read error. $message" }

    # Files on a share are found and read in a different way. Go through the
    # share that Windows has for each of its own drives, if this user may.
    $share = "\\localhost\$($root[0])`$$($root.Substring(2))"
    if ($IsWindows -and (Test-Path -LiteralPath $share)) {
        New-Item -ItemType Directory -Path "$root/far", "$root/none", "$root/linked/sub" | Out-Null
        [IO.File]::WriteAllText("$root/linked/file.txt", 'text')
        New-Item -ItemType Junction -Path "$root/linked/sub/link" -Target $mixed | Out-Null
        foreach ($ext in 'krm','zip','rar','arj') {
            Invoke-KramTest @('pack', "$share/mixed-entries", "$root/far/mixed-balanced.$ext")
            Assert-SameFile "$root/mixed-balanced.$ext" "$root/far/mixed-balanced.$ext"
            foreach ($bad in 'none','linked','missing') {
                $message = Invoke-KramTest @('pack', "$share/$bad", "$root/far/$bad.$ext") 1
                if ($message -notmatch "Cannot include input.*$bad" -or (Test-Path "$root/far/$bad.$ext")) {
                    throw "Expected $bad to be refused. $message"
                }
            }
            # Files that go to a share are written in a different way too.
            Invoke-KramTest @('pack', $mixed, "$share/back/mixed-balanced.$ext")
            Assert-SameFile "$root/mixed-balanced.$ext" "$root/back/mixed-balanced.$ext"
            Invoke-KramTest @('unpack', "$root/mixed-balanced.$ext", "$share/back/$ext")
            foreach ($name in $paths) { Assert-SameFile "$mixed/$name" "$root/back/$ext/$name" }
        }
    }

    # This solid frame is big enough to start checking files during decode.
    # An error in its last block must still fail the entire operation.
    $solid = Join-Path $root 'solid'
    [void][IO.Directory]::CreateDirectory($solid)
    $block = [byte[]]::new(98304)
    foreach ($i in 0..15) {
        $random.NextBytes($block)
        [IO.File]::WriteAllText("$solid/$i.txt", [Convert]::ToBase64String($block))
    }
    Invoke-KramTest @('pack', $solid, "$root/solid.krm", '--mode', 'fast')
    $info = Invoke-KramTest @('info', "$root/solid.krm")
    if ($info -notmatch 'Zstd') { throw "Expected a solid Zstd frame. $info" }
    Invoke-KramTest @('verify', "$root/solid.krm")
    Push-Location -LiteralPath $root
    try {
        Invoke-KramTest @('unpack', 'solid.krm', 'relative')
        foreach ($i in 0..15) { Assert-SameFile "$solid/$i.txt" "$root/relative/$i.txt" }
        $null = Invoke-KramTest @('unpack', 'solid.krm', 'relative') 1
    } finally { Pop-Location }
    $damaged = [IO.File]::ReadAllBytes("$root/solid.krm")
    $damaged[-1] = $damaged[-1] -bxor 128
    [IO.File]::WriteAllBytes("$root/solid-damaged.krm", $damaged)
    $null = Invoke-KramTest @('verify', "$root/solid-damaged.krm") 1

    # A valid XZ end marker followed by extra bytes inside the declared
    # manifest must fail, even if the payload starts at the right offset.
    $mixedData = [IO.File]::ReadAllBytes("$root/mixed-balanced.krm")
    if ($mixedData[6] -ne 2) { throw 'Expected a compressed XZ manifest' }
    $size = [BitConverter]::ToUInt32($mixedData, 7)
    [BitConverter]::GetBytes([uint32]($size + 1)).CopyTo($mixedData, 7)
    $file = [IO.File]::Create("$root/extra.krm")
    try {
        $file.Write($mixedData, 0, 11 + $size)
        $file.WriteByte(0)
        $file.Write($mixedData, 11 + $size, $mixedData.Length - 11 - $size)
    } finally { $file.Dispose() }
    $null = Invoke-KramTest @('info', "$root/extra.krm") 1

    # A flat 256 x 256 grayscale JPEG. Change only the DC code counts.
    # A damaged table must bypass the transform and preserve the input.
    $jpegHead = @(255,216,255,219,0,67,0) + (@(1) * 64) +
                @(255,192,0,11,8,1,0,1,0,1,1,17,0,255,196,0,40,0)
    $jpegTail = (@(0) * 13) + @(0,1,2,16,1) + (@(0) * 16) +
                @(255,218,0,8,1,1,0,0,63,0) + (@(0) * 256) + @(255,217)
    foreach ($name in 'valid','damaged') {
        $counts = if ($name -eq 'valid') { @(1,0,2) } else { @(2,0,1) }
        [IO.File]::WriteAllBytes("$root/$name.jpg", $jpegHead + $counts + $jpegTail)
        Invoke-KramTest @('pack', "$root/$name.jpg", "$root/$name.krm", '--mode', 'fast')
        $info = Invoke-KramTest @('info', "$root/$name.krm")
        if (($info -match 'JpegCoded') -ne ($name -eq 'valid')) { throw "Unexpected JPEG transform for $name" }
        Invoke-KramTest @('unpack', "$root/$name.krm", "$root/$name")
        Assert-SameFile "$root/$name.jpg" "$root/$name/$name.jpg"
    }

    # A RAR4 signature, valid main header and end header, then the same archive without its end.
    $rar4 = [Convert]::FromBase64String("UmFyIRoHAM+QcwAADQAAAAAAAAAEsHsAAAcA")
    [IO.File]::WriteAllBytes("$root/v4.rar", $rar4)
    $null = Invoke-KramTest @('verify', "$root/v4.rar")
    [IO.File]::WriteAllBytes("$root/v4.rar", $rar4[0..($rar4.Length-8)])
    $null = Invoke-KramTest @('verify', "$root/v4.rar") 1

    # RAR4, two compressed blocks. The second table swaps the code lengths
    # for A and B using deltas from the first table. Both blocks spell ABBA.
    $tables = [Convert]::FromBase64String('UmFyIRoHAM+QcwAADQAAAAAAAAAAQHQAgCkALgAAAAgAAAACo5mg5wBgj1wdMwkAIAAAAHRhYmxlLnR4dAiMAAAAAAAAwAz7Zn/9ROfXr14RePU4SIwAAAAAAADADPtm//1Bz4deHCBx8WAEsHsAAAcA')
    [IO.File]::WriteAllBytes("$root/tables.rar", $tables)
    Invoke-KramTest @('verify', "$root/tables.rar")
    Invoke-KramTest @('unpack', "$root/tables.rar", "$root/tables")
    if ([IO.File]::ReadAllText("$root/tables/table.txt") -cne 'ABBAABBA') { throw 'Bad RAR4 table reuse' }

    # Big RAR entries are checked and written while they are decoded. Repeat
    # bytes from the far end of the 256 KiB dictionary, across every step.
    $wide = [byte[]]::new(24MB + 77)
    [Random]::new(91).NextBytes($wide)
    foreach ($i in 1..95) {
        [Buffer]::BlockCopy($wide, ($i - 1) * 256KB + $i, $wide, $i * 256KB, 150KB)
    }
    [IO.File]::WriteAllBytes("$root/wide.bin", $wide)
    Invoke-KramTest @('pack', "$root/wide.bin", "$root/wide.rar", '--mode', 'fast')
    Invoke-KramTest @('verify', "$root/wide.rar")
    Invoke-KramTest @('unpack', "$root/wide.rar", "$root/wide")
    Assert-SameFile "$root/wide.bin" "$root/wide/wide.bin"
    [IO.File]::WriteAllText("$root/wide/wide.bin", 'keep')
    $null = Invoke-KramTest @('unpack', "$root/wide.rar", "$root/wide") 1
    if ([IO.File]::ReadAllText("$root/wide/wide.bin") -ne 'keep') { throw 'Replaced a big RAR output' }
    # Most of the file is written by the time this damage shows.
    $damaged = [IO.File]::ReadAllBytes("$root/wide.rar")
    $damaged[$damaged.Length - 5000] = $damaged[$damaged.Length - 5000] -bxor 16
    [IO.File]::WriteAllBytes("$root/wide-bad.rar", $damaged)
    Assert-RejectedBlocks "$root/wide-bad.rar" "$root/wide-bad"

    $savedTmp = $env:TMP
    $savedTmpDir = $env:TMPDIR
    try {
        $env:TMP = $env:TMPDIR = $root
        Invoke-KramTest @('convert', "$root/sample.zip", "$root/converted.krm", '--mode', 'max')
        # Files up to 1 MiB wait in one scratch file, larger ones in a folder.
        # The result must be the archive that packing the original files gives.
        foreach ($extra in 0, 1) {
            $buf = [byte[]]::new(1MB + $extra)
            $random.NextBytes($buf)
            [IO.File]::WriteAllBytes("$mixed/limit-$extra.dat", $buf)
        }
        Invoke-KramTest @('pack', $mixed, "$root/direct.krm")
        foreach ($ext in 'krm','zip','rar','arj') {
            Invoke-KramTest @('convert', "$root/direct.krm", "$root/there.$ext")
            Invoke-KramTest @('convert', "$root/there.$ext", "$root/back-$ext.krm")
            Assert-SameFile "$root/direct.krm" "$root/back-$ext.krm"
        }
        # An existing output is refused before any work, so nothing is said
        # about the damaged input.
        $refused = Invoke-KramTest @('convert', "$root/short.zip", "$root/converted.krm") 1
        if ($refused -notmatch 'already exists') { throw "Unpacked for an existing output. $refused" }
        $null = Invoke-KramTest @('verify', "$root/converted.krm")
        if (Get-ChildItem $root -Force -Filter 'kram_conv_*') { throw 'Conversion left files behind' }
    } finally {
        $env:TMP = $savedTmp
        $env:TMPDIR = $savedTmpDir
    }
    $null = Invoke-KramTest @('pack', "$root/missing", "$root/missing.krm") 1
    if (Test-Path "$root/missing.krm") { throw 'Missing input produced an archive' }

    if ($IsWindows) {
        $blocked = [IO.File]::Open("$src/pixels.png", 'Open', 'Read', 'None')
        try {
            $null = Invoke-KramTest @('pack', $src, "$root/locked.krm") 1
            if (Test-Path "$root/locked.krm") { throw 'Locked file was silently skipped' }
        } finally { $blocked.Dispose() }

        # Only a lost connection stops the queue early. With two files in use,
        # the message names the first one in archive order, even though the
        # larger one is read first.
        $busy = "$root/busy"
        New-Item -ItemType Directory -Path $busy | Out-Null
        foreach ($i in 100..399) { [IO.File]::WriteAllText("$busy/$i.txt", "item $i") }
        [IO.File]::WriteAllText("$busy/390.txt", 'large' * 100000)
        $held = foreach ($name in '390','110') {
            [IO.File]::Open("$busy/$name.txt", 'Open', 'Read', 'None')
        }
        try {
            $message = Invoke-KramTest @('pack', $busy, "$root/busy.krm") 1
            if ($message -notmatch 'Error reading file: .*110\.txt' -or $message -match '390') {
                throw "Named the wrong unreadable file: $message"
            }
            foreach ($ext in 'zip','rar','arj') {
                $message = Invoke-KramTest @('pack', $busy, "$root/busy.$ext") 1
                if ($message -notmatch '(110|390)\.txt') { throw "Missing file name: $message" }
            }
        } finally { $held.ForEach({ $_.Dispose() }) }
        if (Get-ChildItem $root -File -Filter 'busy.*') { throw 'Unreadable files produced an archive' }

        # If writing fails, one line says why and where. No other line may
        # blame the archive or the input.
        $denied = New-Item -ItemType Directory -Path "$root/denied"
        $null = icacls $denied.FullName /deny '*S-1-1-0:(WD,AD)'
        foreach ($ext in 'krm','zip','rar','arj') {
            foreach ($run in @('pack', $busy, "$denied/a.$ext"),
                             @('unpack', "$root/there.$ext", "$denied/new"),
                             @('unpack', "$root/there.$ext", $denied.FullName),
                             @('convert', "$root/sample.zip", "$denied/a.$ext")) {
                $message = Invoke-KramTest $run 1
                if ([regex]::Matches($message, '(?m)^Error: no permission to write: .*denied').Count -ne 1 -or
                    [regex]::Matches($message, 'Error').Count -ne 1) {
                    throw "Expected one reason from $run. $message"
                }
            }
        }
        if (Get-ChildItem $denied -Force) { throw 'Wrote to a folder without permission' }
        # Windows only says "path not found" about most paths that are too long.
        foreach ($length in 246, 255, 300) {
            $long = $root
            while ($long.Length -lt $length) { $long += '/' + 'x' * [Math]::Min(100, $length - $long.Length - 1) }
            foreach ($run in @('pack', $busy, "$long/a.krm"), @('unpack', "$root/there.zip", $long)) {
                $message = Invoke-KramTest $run 1
                if ([regex]::Matches($message, '(?m)^Error: the path is too long: ').Count -ne 1) {
                    throw "Expected a path that is too long from $run. $message"
                }
            }
        }
        # A link on the way to the output is refused, and KRAM says so.
        $elsewhere = New-Item -ItemType Directory -Path "$root/elsewhere"
        New-Item -ItemType Junction -Path "$root/way" -Target $elsewhere.FullName | Out-Null
        foreach ($ext in 'krm','zip','rar','arj') {
            foreach ($run in @('pack', $busy, "$root/way/a.$ext"),
                             @('unpack', "$root/there.$ext", "$root/way"),
                             @('unpack', "$root/there.$ext", "$root/way/new")) {
                $message = Invoke-KramTest $run 1
                if ([regex]::Matches($message, '(?m)^Error: a folder on the way is a link or a file: ').Count -ne 1) {
                    throw "Expected the link as the reason from $run. $message"
                }
            }
        }
        if (Get-ChildItem $elsewhere -Force) { throw 'Wrote through a link' }
        [IO.Directory]::Delete("$root/way")
    }

    # Stored v3 manifest with one bucket whose offset is past its payload.
    $bad = "$root/invalid.krm"
    [byte[]]$manifest = @(3,0,0,1,0,1,0,0,15,0,1,1,8,0,1,0,0,0,1,1,1,97,1) +
        ([byte[]]::new(32)) + @(0,0,1,15,1,1,0,0)
    [byte[]]$head = @(75,82,65,77,2,0,0,$manifest.Length,0,0,0)
    [IO.File]::WriteAllBytes($bad, $head + $manifest + @(42))
    $null = Invoke-KramTest @('info', $bad) 1
    $manifest[12] = 0
    [IO.File]::WriteAllBytes($bad, $head + $manifest + @(42))
    $null = Invoke-KramTest @('info', $bad)
    $null = Invoke-KramTest @('unpack', $bad, "$root/bad") 1
    if (Test-Path "$root/bad/a") { throw 'Bad checksum left a file behind' }
    $manifest[21] = 0
    [IO.File]::WriteAllBytes($bad, $head + $manifest + @(42))
    $null = Invoke-KramTest @('info', $bad) 1

    # Legacy CPU1 metadata protects a 16-byte neural payload and points to
    # the stored recovery bytes. It should work without a GPU or model.
    $legacy = [Convert]::FromBase64String('S1JBTQIAAHQAAAADAAMFAAEAAAAFBRUALUNQVTEAEAAAAAAAAADMKMpgyI3H1lz7byN1P9l9pwdjtPPxnZBQ0AyLySNQKQEAAAAFAQlGSVJTVC50eHQFfuRrFk6VMDo4H4vNNyixszGFYSmxmUwRzbuC5uf6OjUAAAEABQEAAEtSTjYtVEVTVDAwMDAwMDBGaXJzdA==')
    [IO.File]::WriteAllBytes("$root/legacy.krm", $legacy)
    Invoke-KramTest @('unpack', "$root/legacy.krm", "$root/legacy")
    if ([IO.File]::ReadAllText("$root/legacy/FIRST.txt") -cne 'First') { throw 'Bad CPU1 recovery' }
    $legacy[-21] = $legacy[-21] -bxor 1
    [IO.File]::WriteAllBytes("$root/legacy.krm", $legacy)
    $null = Invoke-KramTest @('verify', "$root/legacy.krm") 1

    # Two valid entries name the same destination. They must never race.
    $duplicate = [Convert]::FromBase64String('S1JBTQIAAH4AAAADAAALAAEAAAAACwsAAAIAAAAFAAAFBgIJRklSU1QudHh0BX7kaxZOlTA6OB+LzTcosbMxhWEpsZlMEc27gubn+jo1AAABAAUBAAAJRklSU1QudHh0BnR02EpjDqpAIY7ErTmjh6CIHPRpMqh1FCJ/wWjp1J2FAAABAAYBAgBGaXJzdFNlY29uZA==')
    [IO.File]::WriteAllBytes("$root/duplicate.krm", $duplicate)
    $null = Invoke-KramTest @('unpack', "$root/duplicate.krm", "$root/duplicate") 1
    if ([IO.File]::ReadAllText("$root/duplicate/FIRST.txt") -cne 'First') { throw 'Wrong entry won' }
    $null = Invoke-KramTest @('convert', "$root/duplicate.krm", "$root/duplicate.zip") 1
    if (Test-Path "$root/duplicate.zip") { throw 'Converted two files with one name' }
    # Here the name is taken while the large one is still being written.
    $zip = [IO.Compression.ZipFile]::Open("$root/same.zip", 'Create')
    try {
        foreach ($size in 24MB, 9) {
            $stream = $zip.CreateEntry('same.bin', 'NoCompression').Open()
            try { $stream.Write([byte[]]::new($size)) } finally { $stream.Dispose() }
        }
    } finally { $zip.Dispose() }
    # On a share the unfinished file is deleted in a different way.
    $places = @("$root/same")
    if ($IsWindows -and (Test-Path -LiteralPath $share)) { $places += "$share/same-far" }
    foreach ($place in $places) {
        $message = Invoke-KramTest @('unpack', "$root/same.zip", $place) 1
        if ([regex]::Matches($message, 'Destination already exists.*same\.bin').Count -ne 1) {
            throw "Expected the taken name. $message"
        }
        if (@(Get-ChildItem -LiteralPath $place -Force).Count -ne 1) { throw "Expected one file in $place" }
    }

    # Exercise matching and early rejection of DEFLATE streams. A sync flush
    # changes the stream layout without changing any of its decompressed bytes.
    $variants = "$root/variants"
    $lines = (1..4096 | ForEach-Object { "Text for compression test line $_." }) -join [char]10
    $plain = [Text.Encoding]::UTF8.GetBytes($lines)
    foreach ($name in 'normal','flushed') {
        New-Item -ItemType Directory -Path "$variants/$name" | Out-Null
        $fs = [IO.File]::Create("$variants/$name.gz")
        try {
            $gz = [IO.Compression.GZipStream]::new($fs, [IO.Compression.CompressionLevel]::Optimal)
            try {
                $gz.Write($plain, 0, 32768)
                if ($name -eq 'flushed') { $gz.Flush() }
                $gz.Write($plain, 32768, $plain.Length - 32768)
            } finally { $gz.Dispose() }
        } finally { $fs.Dispose() }
        # Matching basenames in different folders use a common delta base.
        $text = "$name" + ([string][char]10 * 257) + $lines
        if ($name -eq 'normal') { $text += [char]10 + 'Text for compression test line 1.' + [char]10 }
        [IO.File]::WriteAllText("$variants/$name/report.txt", $text)
    }
    # A Fast ZIP made with the same zlib must still have an exact recipe.
    # This exercises the early comparison on a stream larger than 64 KiB.
    Invoke-KramTest @('pack', "$variants/normal/report.txt", "$root/embedded.zip", '--mode', 'fast')
    Invoke-KramTest @('pack', "$root/embedded.zip", "$root/embedded.krm", '--mode', 'fast')
    if ((Invoke-KramTest @('info', "$root/embedded.krm")) -notmatch 'PreflateCorr') {
        throw 'Skipped a matching DEFLATE recipe'
    }
    Invoke-KramTest @('unpack', "$root/embedded.krm", "$root/embedded-out")
    Assert-SameFile "$root/embedded.zip" "$root/embedded-out/embedded.zip"

    # The original GZIP trailer must survive even if its length is wrong.
    # Use the local ZIP encoder to get a reproducible raw Deflate stream.
    $csv = "$root/rows.csv"
    [IO.File]::WriteAllLines($csv, [string[]](1..4096 | ForEach-Object { "$_,$($_ * 2),group$($_ % 7)" }))
    Invoke-KramTest @('pack', $csv, "$root/rows.zip", '--mode', 'fast')
    $entry = [IO.File]::ReadAllBytes("$root/rows.zip")
    $start = 30 + [BitConverter]::ToUInt16($entry, 26) + [BitConverter]::ToUInt16($entry, 28)
    $compressed = [BitConverter]::ToUInt32($entry, 18)
    [byte[]]$wrapped = @(31,139,8,0,0,0,0,0,0,3) + $entry[$start..($start + $compressed - 1)] + $entry[14..17]
    foreach ($hint in 4096, 200000, 4294967295) {
        $gzPath = "$root/rows.csv.gz"
        [IO.File]::WriteAllBytes($gzPath, $wrapped + [BitConverter]::GetBytes([uint32]$hint))
        $archive = "$root/rows-$hint.krm"
        Invoke-KramTest @('pack', $gzPath, $archive, '--mode', 'fast')
        $info = Invoke-KramTest @('info', $archive)
        if ($info -notmatch 'PreflateCorr' -or $info -notmatch 'ColumnNumeric') {
            throw "Missing nested table for GZIP size hint $hint"
        }
        Invoke-KramTest @('unpack', $archive, "$root/rows-$hint")
        Assert-SameFile $gzPath "$root/rows-$hint/rows.csv.gz"
    }

    # A document with multiple large compressed members exercises the
    # parallel recipe search and reconstruction. A false size hint must
    # only change scheduling, never the bytes in the nested document.
    $members = "$root/members"
    [void][IO.Directory]::CreateDirectory($members)
    foreach ($i in 0..11) {
        [IO.File]::WriteAllText("$members/part-$i.txt", "$i $lines")
    }
    $document = "$root/document.zip"
    Invoke-KramTest @('pack', $members, $document, '--mode', 'fast')
    $documentBytes = [IO.File]::ReadAllBytes($document)
    $directoryOffset = [BitConverter]::ToUInt32($documentBytes, $documentBytes.Length - 6)
    if ([BitConverter]::ToUInt32($documentBytes, $directoryOffset) -ne 0x02014b50) {
        throw 'The test document has no ZIP directory'
    }
    [BitConverter]::GetBytes([uint32]9).CopyTo($documentBytes, $directoryOffset + 24)
    [IO.File]::WriteAllBytes("$root/hint.zip", $documentBytes)
    foreach ($name in 'document','hint') {
        Invoke-KramTest @('pack', "$root/$name.zip", "$root/$name.krm", '--mode', 'fast')
        if ((Invoke-KramTest @('info', "$root/$name.krm")) -notmatch 'PreflateCorr') {
            throw "Skipped the embedded ZIP transform in $name"
        }
        Invoke-KramTest @('unpack', "$root/$name.krm", "$root/$name-out")
        Assert-SameFile "$root/$name.zip" "$root/$name-out/$name.zip"
    }

    # Thirteen small ZIP files that unpack to 780 MiB. This is a little more
    # than KRAM holds in memory for files of their size, so the last one stays
    # partly packed. Readers refuse a block above 512 MiB, so the packer must
    # divide the others. One ZIP that holds them all has a lower limit.
    $zips = "$root/zips"
    [void][IO.Directory]::CreateDirectory($zips)
    [void][IO.Directory]::CreateDirectory("$root/zeros")
    $zeros = [byte[]]::new(3MB)
    foreach ($i in 1..13) {
        foreach ($part in 1..20) {
            # Deduplication must not find any equal parts.
            for ($at = 0; $at -lt $zeros.Length; $at += 32KB) {
                [BitConverter]::GetBytes([int]($at + 20 * $i + $part)).CopyTo($zeros, $at)
            }
            [IO.File]::WriteAllBytes("$root/zeros/$part.bin", $zeros)
        }
        Invoke-KramTest @('pack', "$root/zeros", "$zips/$i.zip", '--mode', 'fast')
    }
    Invoke-KramTest @('pack', $zips, "$root/nested.zip", '--mode', 'fast')
    Invoke-KramTest @('pack', $zips, "$root/zips.krm", '--mode', 'fast')
    if ((Invoke-KramTest @('info', "$root/zips.krm")) -notmatch 'PreflateCorr') {
        throw 'Skipped the embedded ZIP transform in zips'
    }
    Invoke-KramTest @('unpack', "$root/zips.krm", "$root/zips-out")
    foreach ($i in 1..13) { Assert-SameFile "$zips/$i.zip" "$root/zips-out/$i.zip" }
    # What stays packed must not depend on which worker came first.
    Invoke-KramTest @('pack', $zips, "$root/zips-again.krm", '--mode', 'fast')
    Assert-SameFile "$root/zips.krm" "$root/zips-again.krm"
    # A single one in another ZIP takes a few KiB, but still unpacks to 60 MiB.
    Invoke-KramTest @('pack', "$zips/1.zip", "$root/deep.zip", '--mode', 'fast')
    foreach ($name in 'nested','deep') {
        Invoke-KramTest @('pack', "$root/$name.zip", "$root/$name.krm", '--mode', 'fast')
        if ((Invoke-KramTest @('info', "$root/$name.krm")) -notmatch 'PreflateCorr') {
            throw "Skipped the embedded ZIP transform in $name"
        }
        Invoke-KramTest @('unpack', "$root/$name.krm", "$root/$name-out")
        Assert-SameFile "$root/$name.zip" "$root/$name-out/$name.zip"
    }

    # The streams of a large PDF go through the same team. One of them has
    # damage and must stay as it is.
    $pdf = [IO.MemoryStream]::new()
    $pdf.Write([Text.Encoding]::ASCII.GetBytes("%PDF-1.4`n"))
    $stream = [byte[]]$entry[$start..($start + $compressed - 1)]
    foreach ($i in 0..([int](2MB / $compressed))) {
        $pdf.Write([Text.Encoding]::ASCII.GetBytes("$i 0 obj`nstream`n"))
        $pdf.Write([byte[]](0x78, 0x9c))
        if ($i -eq 5) { $stream[99] = $stream[99] -bxor 1 }
        $pdf.Write($stream)
        if ($i -eq 5) { $stream[99] = $stream[99] -bxor 1 }
        $pdf.Write([Text.Encoding]::ASCII.GetBytes("sum.`nendstream`nendobj`n"))
    }
    [IO.File]::WriteAllBytes("$root/manual.pdf", $pdf.ToArray())
    Invoke-KramTest @('pack', "$root/manual.pdf", "$root/manual.krm", '--mode', 'fast')
    if ((Invoke-KramTest @('info', "$root/manual.krm")) -notmatch 'PreflateCorr') {
        throw 'Skipped the streams of a PDF'
    }
    Invoke-KramTest @('unpack', "$root/manual.krm", "$root/manual-out")
    Assert-SameFile "$root/manual.pdf" "$root/manual-out/manual.pdf"

    # Identical transforms may be shared, including between a duplicate
    # and a later delta base. Every path must still get its own checked output.
    $copySet = "$root/copies"
    foreach ($i in 0..11) {
        $dir = "$copySet/v$i"
        [void][IO.Directory]::CreateDirectory($dir)
        [IO.File]::Copy("$root/embedded.zip", "$dir/report.zip")
        [IO.File]::Copy("$variants/normal/report.txt", "$dir/reference.txt")
        $suffix = if ($i % 3) { 'changed' } else { 'original' }
        [IO.File]::WriteAllText("$dir/notes.txt", "$lines$suffix")
        [IO.File]::Copy("$dir/notes.txt", "$dir/$i.bak")
    }
    Invoke-KramTest @('pack', $copySet, "$root/copies.krm", '--mode', 'fast')
    Invoke-KramTest @('verify', "$root/copies.krm")
    Invoke-KramTest @('unpack', "$root/copies.krm", "$root/copies-out")
    foreach ($item in Get-ChildItem -LiteralPath $copySet -File -Recurse) {
        $name = [IO.Path]::GetRelativePath($copySet, $item.FullName)
        Assert-SameFile $item.FullName "$root/copies-out/$name"
    }
    Invoke-KramTest @('convert', "$root/copies.krm", "$root/copies.zip")
    Invoke-KramTest @('convert', "$root/copies.zip", "$root/copies-back.krm", '--mode', 'fast')
    Assert-SameFile "$root/copies.krm" "$root/copies-back.krm"

    [IO.File]::WriteAllText("$variants/middle.txt", 'x' * (2MB + 1))
    if ($Large) {
        # Keep the delta base live across two input batches. Also exercise
        # reuse of the 1,024 slots in the ordered archive writers.
        foreach ($i in 1..1024) { [IO.File]::WriteAllText("$variants/m-$i.txt", "entry $i") }
        foreach ($ext in 'zip','arj','rar') {
            Invoke-KramTest @('pack', $variants, "$root/queue.$ext", '--mode', 'fast')
            Invoke-KramTest @('unpack', "$root/queue.$ext", "$root/queue-$ext")
            foreach ($i in 1..1024) {
                if ([IO.File]::ReadAllText("$root/queue-$ext/m-$i.txt") -ne "entry $i") {
                    throw "Reused the wrong slot for $ext entry $i"
                }
            }
        }
    }
    Invoke-KramTest @('pack', $variants, "$root/variants.krm", '--mode', 'fast')
    if ((Invoke-KramTest @('info', "$root/variants.krm")) -notmatch 'ColumnSmallIds') {
        throw 'Expected line references between the two report files'
    }
    Invoke-KramTest @('verify', "$root/variants.krm")
    Invoke-KramTest @('unpack', "$root/variants.krm", "$root/variant-out")
    foreach ($name in 'normal','flushed') {
        Assert-SameFile "$variants/$name.gz" "$root/variant-out/$name.gz"
        Assert-SameFile "$variants/$name/report.txt" "$root/variant-out/$name/report.txt"
    }
    Assert-SameFile "$variants/middle.txt" "$root/variant-out/middle.txt"

    # Exercise shared dictionary IDs, signed values, byte planes, varying
    # strings, empty cells, CRLF and an unterminated final row.
    $rows = foreach ($i in 1..8192) {
        $ip = "10.0.$($i -shr 8).$($i % 256)"
        $hex = $i.ToString('X8')
        "$($i % 13),$($i - 1500),$i.25ms,$ip,$hex,word-$i,,fixed"
    }
    $table = 'group,offset,time,ip,hex,label,empty,constant' + "`r`n" + ($rows -join "`r`n")
    [IO.File]::WriteAllText("$root/rows.csv", $table)
    Invoke-KramTest @('pack', "$root/rows.csv", "$root/rows.krm", '--mode', 'balanced')
    if ((Invoke-KramTest @('info', "$root/rows.krm")) -notmatch 'ColumnNumeric') {
        throw 'Expected column compression'
    }
    Invoke-KramTest @('verify', "$root/rows.krm")
    Invoke-KramTest @('unpack', "$root/rows.krm", "$root/rows")
    Assert-SameFile "$root/rows.csv" "$root/rows/rows.csv"

    # Cross several LZMA2 piece boundaries and end with short pieces.
    # Check that the saved predictors also work on the final audio block.
    $parts = "$root/parts"
    New-Item -ItemType Directory -Path $parts | Out-Null
    $rng = [Random]::new(594)
    $lines = [Text.StringBuilder]::new(3MB)
    for ($i = 0; $i -lt 18000; $i++) {
        $line = "sample $i reading $($rng.Next()) revision $($i % 153)"
        [void]$lines.Append($line.PadRight(127)).Append([char]10)
    }
    [IO.File]::WriteAllText("$parts/records.txt", $lines.ToString() + 'tail')
    $values = [double[]]::new(262155)
    for ($i = 0; $i -lt $values.Length; $i++) { $values[$i] = [Math]::Sin($i / 93.0) }
    $bytes = [byte[]]::new($values.Length * 8)
    [Buffer]::BlockCopy($values, 0, $bytes, 0, $bytes.Length)
    [IO.File]::WriteAllBytes("$parts/wave.f64", $bytes)
    $pcm = [int16[]]::new(131097)
    for ($i = 0; $i -lt $pcm.Length; $i++) { $pcm[$i] = 32000 * $values[$i] }
    $wav = [byte[]]::new(44 + $pcm.Length * 2)
    [Convert]::FromHexString('524946460000000057415645666D7420100000000100010080BB000000770100020010006461746100000000').CopyTo($wav, 0)
    [BitConverter]::GetBytes([int]($wav.Length - 8)).CopyTo($wav, 4)
    [BitConverter]::GetBytes([int]($wav.Length - 44)).CopyTo($wav, 40)
    [Buffer]::BlockCopy($pcm, 0, $wav, 44, $wav.Length - 44)
    [IO.File]::WriteAllBytes("$parts/tone.wav", $wav)
    foreach ($mode in 'fast','balanced','max') {
        $archive = "$root/parts-$mode.krm"
        Invoke-KramTest @('pack', $parts, $archive, '--mode', $mode)
        $layout = Invoke-KramTest @('info', $archive)
        if ($layout -notmatch 'FloatPlanes' -or $layout -notmatch 'AudioResiduals' -or
            $layout -notmatch 'TextProse') { throw "Expected transformed streams in $mode. $layout" }
        if ($mode -ne 'fast' -and $layout -notmatch 'FloatPlanes\s+Lzma2') {
            throw "Expected an LZMA2 float stream in $mode. $layout"
        }
        Invoke-KramTest @('verify', $archive)
        Invoke-KramTest @('unpack', $archive, "$root/parts-$mode")
        foreach ($name in 'records.txt','wave.f64','tone.wav') {
            Assert-SameFile "$parts/$name" "$root/parts-$mode/$name"
        }
    }

    # Cross many input and output windows with literals and matches.
    # The reader must check the CRC before publishing a streamed file.
    $arjData = [byte[]]::new(1MB + 113)
    [Random]::new(6389).NextBytes($arjData)
    for ($pos = 0; $pos + 8192 -le $arjData.Length; $pos += 8192) {
        [Buffer]::BlockCopy($arjData, $pos, $arjData, $pos + 4096, 4096)
    }
    [IO.File]::WriteAllBytes("$root/window.bin", $arjData)
    foreach ($mode in 'fast','balanced') {
        $archive = "$root/window-$mode.arj"
        Invoke-KramTest @('pack', "$root/window.bin", $archive, '--mode', $mode)
        $packed = [IO.File]::ReadAllBytes($archive)
        $entry = 10 + [BitConverter]::ToUInt16($packed, 2)
        $method = if ($mode -eq 'fast') { 4 } else { 1 }
        if ($packed[$entry + 9] -ne $method) { throw "ARJ did not use method $method" }
        Invoke-KramTest @('unpack', $archive, "$root/window-$mode")
        Assert-SameFile "$root/window.bin" "$root/window-$mode/window.bin"
        $payload = $entry + 10 + [BitConverter]::ToUInt16($packed, $entry + 2)
        $change = $payload + 250KB
        $packed[$change] = $packed[$change] -bxor 1
        [IO.File]::WriteAllBytes("$root/changed-$mode.arj", $packed)
        $null = Invoke-KramTest @('unpack', "$root/changed-$mode.arj", "$root/changed-$mode") 1
        if (Get-ChildItem -LiteralPath "$root/changed-$mode" -File -Force -ErrorAction SilentlyContinue) {
            throw "Failed ARJ method $method left output behind"
        }
    }

    # ZIP packs these files in pieces and has to give other programs one
    # normal stream. Every format stores a big file that cannot shrink.
    $big = "$root/big"
    [void][IO.Directory]::CreateDirectory($big)
    $noise = [byte[]]::new(5MB + 57)
    [Random]::new(88).NextBytes($noise)
    $lines = [Text.StringBuilder]::new(19MB)
    foreach ($i in 1..500000) { [void]$lines.Append($i * 7919).Append(" ready to pack`n") }
    $lines = [Text.Encoding]::ASCII.GetBytes($lines.ToString())
    [IO.File]::WriteAllBytes("$big/noise.bin", $noise)
    [IO.File]::WriteAllBytes("$big/lines.txt", $lines)
    [IO.File]::WriteAllBytes("$big/both.dat", $noise + $lines + $noise)
    foreach ($ext in 'zip','rar','arj') {
        $archive = "$root/big.$ext"
        Invoke-KramTest @('pack', $big, $archive, '--mode', 'fast')
        Invoke-KramTest @('verify', $archive)
        Invoke-KramTest @('unpack', $archive, "$root/big-$ext")
        foreach ($name in 'noise.bin','lines.txt','both.dat') {
            Assert-SameFile "$big/$name" "$root/big-$ext/$name"
        }
        $info = Invoke-KramTest @('info', $archive)
        if ($info -notmatch "Store\s+$($noise.Length)\s+$($noise.Length) .* noise.bin") {
            throw "Big file was not stored in $ext. $info"
        }
        if ((Get-Item $archive).Length -gt 3 * $noise.Length + $lines.Length) {
            throw "Big file was not packed in $ext. $info"
        }
    }
    $zip = [IO.Compression.ZipFile]::OpenRead("$root/big.zip")
    try {
        foreach ($entry in $zip.Entries) {
            $stream = $entry.Open()
            try { $hash = (Get-FileHash -InputStream $stream).Hash } finally { $stream.Dispose() }
            if ($hash -ne (Get-FileHash "$big/$($entry.FullName)").Hash) {
                throw "Wrong ZIP content in $($entry.FullName)"
            }
        }
    } finally { $zip.Dispose() }
    Invoke-KramTest @('pack', "$big/both.dat", "$root/both.zip")
    $data = [IO.File]::ReadAllBytes("$root/both.zip")
    foreach ($change in 3MB, 6MB, ($data.Length - 3MB)) {
        $data[$change] = $data[$change] -bxor 4
        [IO.File]::WriteAllBytes("$root/both-$change.zip", $data)
        Assert-RejectedBlocks "$root/both-$change.zip" "$root/both-$change"
        $data[$change] = $data[$change] -bxor 4
    }

    # Workers read neighbouring ZIP entries together. The large file keeps
    # this archive from being read whole. Damage to one entry must leave out
    # that file alone, not the others that came with the same read.
    $crowd = "$root/crowd"
    foreach ($i in 0..29) { New-Item -ItemType Directory -Path "$crowd/d$i" | Out-Null }
    foreach ($i in 0..1499) {
        [IO.File]::WriteAllText("$crowd/d$($i % 30)/f$i.txt", "entry $i " * ($i % 200))
    }
    $noise = [byte[]]::new(9MB)
    [Random]::new(1188).NextBytes($noise)
    [IO.File]::WriteAllBytes("$crowd/noise.bin", $noise)
    $archive = "$root/crowd.zip"
    Invoke-KramTest @('pack', $crowd, $archive, '--mode', 'fast')
    Invoke-KramTest @('unpack', $archive, "$root/crowd-out")
    $packed = [IO.File]::ReadAllBytes($archive)
    $name = 'd17/f767.txt'
    # Its data follows the name in the local header, the first match.
    $change = [Text.Encoding]::Latin1.GetString($packed).IndexOf($name) + $name.Length + 4
    $packed[$change] = $packed[$change] -bxor 1
    [IO.File]::WriteAllBytes("$root/crowd-bad.zip", $packed)
    $report = Invoke-KramTest @('verify', "$root/crowd-bad.zip") 1
    if ($report -notmatch '1500/1501 files' -or $report -notmatch "on $name") {
        throw "Expected damage in $name alone. $report"
    }
    $null = Invoke-KramTest @('unpack', "$root/crowd-bad.zip", "$root/crowd-bad") 1
    foreach ($dir in 'crowd-out','crowd-bad') {
        Assert-SameFile "$crowd/noise.bin" "$root/$dir/noise.bin"
        foreach ($i in 0..1499) {
            $file = "d$($i % 30)/f$i.txt"
            if ($dir -eq 'crowd-bad' -and $file -eq $name) { continue }
            if ([IO.File]::ReadAllText("$root/$dir/$file") -ne "entry $i " * ($i % 200)) {
                throw "Wrong content in $dir/$file"
            }
        }
        $count = @(Get-ChildItem -LiteralPath "$root/$dir" -Recurse -File -Force).Count
        if ($count -ne $(if ($dir -eq 'crowd-bad') { 1500 } else { 1501 })) {
            throw "Expected only the damaged file to be missing in $dir, found $count"
        }
    }

    # Every region looks random in isolation. The last 512 KiB repeat
    # earlier bytes at an unaligned offset and must still compress.
    $noise = [byte[]]::new(2MB)
    [Random]::new(4231).NextBytes($noise)
    [Buffer]::BlockCopy($noise, 73, $noise, $noise.Length - 512KB, 512KB)
    [IO.File]::WriteAllBytes("$root/repeated.bin", $noise)
    foreach ($mode in 'balanced','max') {
        $archive = "$root/repeated-$mode.krm"
        Invoke-KramTest @('pack', "$root/repeated.bin", $archive, '--mode', $mode)
        if ((Get-Item $archive).Length -gt ($noise.Length - 400KB)) {
            throw "Missed long-distance repetition in $mode"
        }
        Invoke-KramTest @('unpack', $archive, "$root/repeated-$mode")
        Assert-SameFile "$root/repeated.bin" "$root/repeated-$mode/repeated.bin"
    }

    if ($Large) {
        # Each RAR search depth wraps its table many times on this input.
        foreach ($mode in 'fast','balanced','max') {
            $archive = "$root/positions-$mode.rar"
            Invoke-KramTest @('pack', "$root/repeated.bin", $archive, '--mode', $mode)
            Invoke-KramTest @('unpack', $archive, "$root/positions-$mode")
            Assert-SameFile "$root/repeated.bin" "$root/positions-$mode/repeated.bin"
        }
        # Mix a stored bucket with a large single-column text stream. The
        # completed binary output can be staged while the last encoder runs.
        $staged = "$root/staged"
        New-Item -ItemType Directory -Path $staged | Out-Null
        $noise = [byte[]]::new(4MB + 57)
        [Random]::new(17).NextBytes($noise)
        [IO.File]::WriteAllBytes("$staged/data.bin", $noise)
        $column = [Text.StringBuilder]::new(9MB)
        $padding = 'a' * 1000
        foreach ($i in 1..9000) {
            [void]$column.Append($i.ToString('D6')).Append($padding).Append([char]10)
        }
        [IO.File]::WriteAllText("$staged/values.csv", $column.ToString())
        Invoke-KramTest @('pack', $staged, "$root/staged.krm", '--mode', 'balanced')
        Invoke-KramTest @('unpack', "$root/staged.krm", "$root/staged-out")
        Assert-SameFile "$staged/data.bin" "$root/staged-out/data.bin"
        Assert-SameFile "$staged/values.csv" "$root/staged-out/values.csv"

        # A full direct batch is 16 eight-MiB blocks on a 16-core machine.
        # Include a final partial block on each side of that boundary.
        $direct = Join-Path $root 'blocks.bin'
        $random = [Random]::new(579)
        $block = [byte[]]::new(8MB)
        $file = [IO.File]::Open($direct, [IO.FileMode]::CreateNew)
        try {
            foreach ($i in 1..16) {
                $random.NextBytes($block)
                # An unaligned, local repeat gives a large Zstd frame that
                # fits in the decoder's shared input and output allocation.
                [Buffer]::BlockCopy($block, 929, $block, 1MB, 768KB)
                $file.Write($block)
            }
            $file.WriteByte(33)
        } finally { $file.Dispose() }
        foreach ($delta in 1, 0, -1) {
            $file = [IO.File]::Open($direct, [IO.FileMode]::Open)
            try { $file.SetLength(128MB + $delta) } finally { $file.Dispose() }
            $archive = "$root/blocks-$delta.krm"
            Invoke-KramTest @('pack', $direct, $archive, '--mode', 'fast')
            if ((Get-Item -LiteralPath $archive).Length -ge 125MB) { throw 'Expected compressed blocks' }
            Invoke-KramTest @('verify', $archive)
            Invoke-KramTest @('unpack', $archive, "$root/blocks-$delta")
            Assert-SameFile $direct "$root/blocks-$delta/blocks.bin"
            # Preserve all lengths and damage a frame in the middle.
            $file = [IO.File]::Open($archive, [IO.FileMode]::Open)
            try {
                $file.Position = 32MB + 77
                $old = $file.ReadByte()
                $file.Position--
                $file.WriteByte($old -bxor 128)
            } finally { $file.Dispose() }
            Assert-RejectedBlocks $archive "$root/blocks-bad-$delta"
        }

        # Balanced can compress all 16 blocks at the same time. They must
        # still be joined in order, up to the short last one.
        $archive = "$root/blocks-balanced.krm"
        Invoke-KramTest @('pack', $direct, $archive, '--mode', 'balanced')
        Invoke-KramTest @('unpack', $archive, "$root/blocks-balanced")
        Assert-SameFile $direct "$root/blocks-balanced/blocks.bin"

        # Alternate stored data and compressed frames, with a short final
        # range. Exercise the direct writer and the parallel restore path.
        $file = [IO.File]::Open($direct, [IO.FileMode]::Open)
        try {
            $file.SetLength(72MB + 37)
            $random.NextBytes($block)
            $file.Write($block)
            $file.Write([byte[]]::new(8MB))
        } finally { $file.Dispose() }
        $archive = "$root/mixed-blocks.krm"
        Invoke-KramTest @('pack', $direct, $archive, '--mode', 'balanced')
        $layout = Invoke-KramTest @('info', $archive)
        if ($layout -notmatch 'RawBinary\s+Store' -or $layout -notmatch 'RawBinary\s+Zstd') {
            throw 'Expected both stored and compressed frames'
        }
        Invoke-KramTest @('unpack', $archive, "$root/mixed-blocks")
        Assert-SameFile $direct "$root/mixed-blocks/blocks.bin"
        $null = Invoke-KramTest @('unpack', $archive, "$root/mixed-blocks") 1
        Assert-SameFile $direct "$root/mixed-blocks/blocks.bin"
        if ($IsWindows) {
            foreach ($at in 1MB, ((Get-Item $archive).Length - 1)) { Assert-ReadError $archive $at }
        }
        $file = [IO.File]::Open($archive, [IO.FileMode]::Open)
        try {
            $file.Position = 1MB
            $old = $file.ReadByte()
            $file.Position--
            $file.WriteByte($old -bxor 1)
        } finally { $file.Dispose() }
        Assert-RejectedBlocks $archive "$root/mixed-damaged"

        # Repair the stored range, then damage the magic of the next frame.
        # This fails during decoding, before the final file digest check.
        $file = [IO.File]::Open($archive, [IO.FileMode]::Open)
        try {
            $file.Position = 1MB
            $file.WriteByte($old)
            $file.Position = 0
            $header = [byte[]]::new(11)
            if ($file.Read($header, 0, 11) -ne 11) { throw 'Missing archive header' }
            $file.Position = 11 + [BitConverter]::ToUInt32($header, 7) + 8MB
            if ($file.ReadByte() -ne 0x28) { throw 'Expected a Zstd frame after the stored block' }
            $file.Position--
            $file.WriteByte(0)
        } finally { $file.Dispose() }
        Assert-RejectedBlocks $archive "$root/mixed-bad-frame"

        # Nine identical blocks fit a direct batch on a large host. The
        # Balanced encoder must still share repeats across block boundaries.
        $file = [IO.File]::Create($direct)
        try {
            foreach ($i in 1..9) { $file.Write($block) }
        } finally { $file.Dispose() }
        $archive = "$root/shared-blocks.krm"
        Invoke-KramTest @('pack', $direct, $archive, '--mode', 'balanced')
        $layout = Invoke-KramTest @('info', $archive)
        # Four workers need 96 MiB, and packing can use half of what is free.
        # Allow for memory use changing between packing and this check.
        $available = if ($IsWindows) {
            $os = Get-CimInstance -ClassName Win32_OperatingSystem
            [math]::Min($os.FreePhysicalMemory, $os.FreeVirtualMemory) * 1KB
        } else {
            [long]((Select-String '^MemFree:\s+(\d+)' /proc/meminfo).Matches.Groups[1].Value) * 1KB
        }
        if ([Environment]::ProcessorCount -ge 4 -and $available -ge 1GB -and
            ($layout -notmatch 'dedup saved [1-9]' -or (Get-Item -LiteralPath $archive).Length -ge 36MB)) {
            throw "Expected repeated blocks to share storage. $layout"
        }
        Invoke-KramTest @('unpack', $archive, "$root/shared-blocks")
        Assert-SameFile $direct "$root/shared-blocks/blocks.bin"

        # Keep the sampled prefixes intact. The rest of every range must
        # still be compared, including the last byte and a partial tail.
        $file = [IO.File]::Open($direct, [IO.FileMode]::Open)
        try {
            $file.Position = 16MB - 1
            $file.WriteByte($block[-1] -bxor 1)
            $file.Position = 32MB + 4095
            $file.WriteByte($block[4095] -bxor 1)
            $file.Position = $file.Length
            $file.Write($block, 0, 129)
            $file.WriteByte($block[129] -bxor 1)
        } finally { $file.Dispose() }
        $archive = "$root/edited-blocks.krm"
        Invoke-KramTest @('pack', $direct, $archive, '--mode', 'balanced')
        Invoke-KramTest @('unpack', $archive, "$root/edited-blocks")
        Assert-SameFile $direct "$root/edited-blocks/blocks.bin"

        # End a full set of 16 blocks with a short, separate final read.
        $file = [IO.File]::Open("$root/tail.bin", [IO.FileMode]::CreateNew)
        try {
            $file.WriteByte(71)
            $file.Position = 128MB - 1
            $file.Write([byte[]](85, 42, 13))
        } finally { $file.Dispose() }
        Invoke-KramTest @('pack', "$root/tail.bin", "$root/tail.krm", '--mode', 'fast')
        Invoke-KramTest @('unpack', "$root/tail.krm", "$root/tail-out")
        Assert-SameFile "$root/tail.bin" "$root/tail-out/tail.bin"

        # Repetition crosses block and batch boundaries at varying offsets.
        $unit = [byte[]]::new(1MB + 71)
        [Random]::new(741).NextBytes($unit)
        $file = [IO.File]::Open("$root/shifted.bin", [IO.FileMode]::CreateNew)
        try {
            foreach ($i in 1..164) { $file.Write($unit) }
            $file.WriteByte(196)
        } finally { $file.Dispose() }
        foreach ($mode in 'balanced','max') {
            $archive = "$root/shifted-$mode.krm"
            Invoke-KramTest @('pack', "$root/shifted.bin", $archive, '--mode', $mode)
            Invoke-KramTest @('unpack', $archive, "$root/shifted-$mode")
            Assert-SameFile "$root/shifted.bin" "$root/shifted-$mode/shifted.bin"
        }
    }

    # Names with a tilde. LONGFI~1.TXT can also be the short name that Windows
    # gives LONGFILENAME.TXT. Then it must be refused, not replace that file.
    $tildes = "$root/tildes"
    New-Item -ItemType Directory -Path "$tildes/~old" | Out-Null
    foreach ($i in 1..100) { [IO.File]::WriteAllText("$tildes/~old/$i.txt", "item $i") }
    foreach ($name in '~$report.docx','notes.txt~','vendors~main.js','~old/.~lock.a.ods#') {
        [IO.File]::WriteAllText("$tildes/$name", $name)
    }
    Invoke-KramTest @('pack', $tildes, "$root/tildes.krm", '--mode', 'fast')
    Invoke-KramTest @('unpack', "$root/tildes.krm", "$root/tildes-out")
    foreach ($item in Get-ChildItem -LiteralPath $tildes -File -Force -Recurse) {
        Assert-SameFile $item.FullName "$root/tildes-out/$([IO.Path]::GetRelativePath($tildes, $item.FullName))"
    }
    [IO.File]::WriteAllText("$tildes/LONGFI~1.TXT", 'short')
    [IO.File]::WriteAllText("$tildes/LONGFILENAME.TXT", 'long')
    Invoke-KramTest @('pack', $tildes, "$root/clash.krm", '--mode', 'fast')
    $clash = & $exe unpack "$root/clash.krm" "$root/clash" 2>&1
    $expected = if ($LASTEXITCODE -eq 0) { 'long short' } else { 'long long' }
    $found = foreach ($name in 'LONGFILENAME.TXT','LONGFI~1.TXT') { [IO.File]::ReadAllText("$root/clash/$name") }
    if ("$found" -ne $expected) { throw "Wrong files for names that clash. $clash" }

    # Exercise exact copies, versions with changed middles and numeric
    # streams with trailing bytes. The large run spans several batches.
    $folder = "$root/folder"
    New-Item -ItemType Directory -Path "$folder/sub" | Out-Null
    [IO.File]::WriteAllBytes("$folder/sub/empty", [byte[]]@())
    [IO.File]::WriteAllBytes("$folder/data.bin", $noise)
    [IO.File]::WriteAllBytes("$folder/sub/copy.bin", $noise)
    foreach ($ext in 'f32','f64') {
        $path = "$folder/odd.$ext"
        [IO.File]::WriteAllBytes($path, $bytes)
        [IO.File]::AppendAllText($path, 'end')
        Copy-Item -LiteralPath $path -Destination "$folder/sub/odd.$ext"
    }
    $copies = if ($Large) { 22 } else { 4 }
    foreach ($i in 1..$copies) {
        $file = [IO.File]::Open("$folder/$i.dat", [IO.FileMode]::CreateNew)
        try {
            $file.WriteByte(19)
            $file.Position = 7MB + 31
            $file.WriteByte($i % 3)
            $file.Position = 16MB + 7
            $file.WriteByte(29)
        } finally { $file.Dispose() }
    }
    foreach ($mode in 'fast','balanced','max') {
        $archive = "$root/folder-$mode.krm"
        Invoke-KramTest @('pack', $folder, $archive, '--mode', $mode)
        Invoke-KramTest @('verify', $archive)
        Invoke-KramTest @('unpack', $archive, "$root/folder-$mode")
        if (@(Get-ChildItem "$root/folder-$mode" -File -Recurse).Count -ne $copies + 7) {
            throw "Wrong file count for $mode folder"
        }
        foreach ($item in Get-ChildItem -LiteralPath $folder -File -Recurse) {
            $relative = [IO.Path]::GetRelativePath($folder, $item.FullName)
            Assert-SameFile $item.FullName "$root/folder-$mode/$relative"
        }
    }
    # On a share the numeric files are rearranged after everything is read.
    if (Test-Path -LiteralPath "$root/far") {
        Invoke-KramTest @('pack', "$share/folder", "$root/far/folder.krm", '--mode', 'fast')
        Assert-SameFile "$root/folder-fast.krm" "$root/far/folder.krm"
    }

    # A large bitmap and a ZIP of 16 others unpack to one block of 120 MB. Each
    # small bitmap in the 50 ZIPs needs it too. Decoding it again every time
    # takes 30 seconds.
    $images = "$root/images"
    New-Item -ItemType Directory -Path $images, "$root/medium", "$root/small" | Out-Null
    foreach ($i in 1..47) {
        $path, $width, $height =
            if ($i -eq 1) { "$images/large.bmp", 4000, 5000 }
            elseif ($i -le 17) { "$root/medium/$i.bmp", 1000, 1250 }
            else { "$root/small/$i.bmp", 32, 32 }
        $bitmap = [byte[]]::new(54 + 3 * $width * $height)
        foreach ($field in @(0, 0x4D42), @(2, $bitmap.Length), @(10, 54), @(14, 40),
                           @(18, $width), @(22, $height), @(26, 0x180001), @(90, $i)) {
            [BitConverter]::GetBytes([int]$field[1]).CopyTo($bitmap, $field[0])
        }
        [IO.File]::WriteAllBytes($path, $bitmap)
    }
    Invoke-KramTest @('pack', "$root/medium", "$images/medium.zip", '--mode', 'fast')
    Invoke-KramTest @('pack', "$root/small", "$root/small.zip", '--mode', 'fast')
    $zip = [IO.File]::ReadAllBytes("$root/small.zip")
    foreach ($i in 1..50) {
        # Change the time of the first entry to make each ZIP different.
        $zip[10] = $i
        [IO.File]::WriteAllBytes("$images/$i.zip", $zip)
    }
    Invoke-KramTimed @('pack', $images, "$root/images.krm", '--mode', 'fast') -Seconds 15
    $info = Invoke-KramTest @('info', "$root/images.krm")
    if ($info -notmatch 'PixelResiduals\s+\S+\s+120\d{6}\s') { throw "Expected one large pixel block. $info" }
    Invoke-KramTimed @('unpack', "$root/images.krm", "$root/images-out") -Seconds 15
    foreach ($item in Get-ChildItem $images -File) {
        Assert-SameFile $item.FullName "$root/images-out/$($item.Name)"
    }
    # Damage the pixel block, the first one. Checking and unpacking take
    # different paths, and both must name a file that needs it.
    $damaged = [IO.File]::ReadAllBytes("$root/images.krm")
    $start = 11 + [BitConverter]::ToUInt32($damaged, 7)
    if ($damaged[$start] -ne 0x28) { throw 'Expected a Zstd frame for the pixels' }
    $damaged[$start] = 0
    [IO.File]::WriteAllBytes("$root/images-bad.krm", $damaged)
    foreach ($arguments in @('verify', "$root/images-bad.krm"), @('unpack', "$root/images-bad.krm", "$root/images-bad")) {
        $failure = Invoke-KramTest $arguments 1
        if ($failure -notmatch 'Failed to restore or verify: \S+\.(bmp|zip)') { throw "No file named. $failure" }
    }
    if (Get-ChildItem "$root/images-bad" -File -Force -ErrorAction SilentlyContinue) { throw 'Damaged pixels left output behind' }

    $many = "$root/many"
    New-Item -ItemType Directory -Path $many | Out-Null
    foreach ($i in 1..300) { [IO.File]::WriteAllText("$many/$i.txt", "item $i") }
    Invoke-KramTest @('pack', $many, "$root/many.krm", '--mode', 'fast')
    Invoke-KramTest @('unpack', "$root/many.krm", "$root/restored")
    if (@(Get-ChildItem "$root/restored" -File).Count -ne 300) { throw 'Missing files' }
    foreach ($i in 1..300) {
        if ([IO.File]::ReadAllText("$root/restored/$i.txt") -ne "item $i") { throw "Bad entry $i" }
    }
    if ($IsWindows) {
        # The C runtime treats NUL like a console. A listing must arrive there
        # whole, in a few large writes instead of one for every file.
        Add-Type -Namespace KramTest -Name Native -MemberDefinition @'
[DllImport("kernel32.dll")]
public static extern bool GetProcessIoCounters(IntPtr process, [Out] ulong[] counters);
'@
        Invoke-KramTest @('pack', $many, "$root/many.zip", '--mode', 'fast')
        $list = @{
            FilePath = $exe; ArgumentList = 'info', "`"$root/many.zip`""
            NoNewWindow = $true; Wait = $true; PassThru = $true
        }
        $null = Start-Process @list -RedirectStandardOutput "$root/listing.txt"
        $process = Start-Process @list -RedirectStandardOutput NUL
        $counters = [ulong[]]::new(6) # Reads, writes, others, then the bytes of each.
        if (![KramTest.Native]::GetProcessIoCounters($process.Handle, $counters)) { throw 'Cannot count writes' }
        if ($counters[1] -gt 20 -or $counters[4] -ne (Get-Item "$root/listing.txt").Length) {
            throw "Listing 300 files took $($counters[1]) writes and $($counters[4]) bytes"
        }
    }
    $tiny = Invoke-KramTest @('pack', "$many/1.txt", "$root/tiny.krm", '--mode', 'neural')
    if ($tiny -match '\[KRAM (CUDA|Neural)') { throw 'Ineligible input started the GPU' }
    Invoke-KramTest @('unpack', "$root/tiny.krm", "$root/tiny")
    Assert-SameFile "$many/1.txt" "$root/tiny/1.txt"

    if ($IsWindows) {
        # GPU libraries may only come from the folder beside kram.exe, never from the
        # current one. These stand-ins are harmless. KRAM reports one that it opens.
        New-Item -ItemType Directory -Path "$root/away/cuda_rt", "$root/alone" | Out-Null
        foreach ($name in 'nvcuda', 'nvrtc64_120_0', 'cublasLt64_12') {
            foreach ($folder in "$root/away", "$root/away/cuda_rt") {
                Copy-Item "$env:SystemRoot/System32/version.dll" "$folder/$name.dll"
            }
        }
        $saved = $exe
        Copy-Item $exe, "$(Split-Path $exe)/KramEngine.dll" "$root/alone" -ErrorAction SilentlyContinue
        $exe = "$root/alone/kram.exe"
        Push-Location "$root/away"
        try { $probe = Invoke-KramTest @('bench', "$root/away/none") } finally { Pop-Location; $exe = $saved }
        if ($probe -match '\[KRAM CUDA\]') { throw 'Opened a GPU library in the current folder' }
    }

    $size = if ($Large) { 4GB + 12345 } else { 65MB + 12345 }
    $file = [IO.File]::Open("$many/large.bin", [IO.FileMode]::CreateNew)
    try {
        $file.WriteByte(11)
        $file.Position = $size
        $file.WriteByte(42)
    } finally { $file.Dispose() }
    # Include small files on either side of a file that spans the read cache.
    [IO.File]::WriteAllText("$many/tail.txt", "last file")
    if ($IsWindows) {
        # Larger folders and single files have their own readers.
        foreach ($name in '150.txt','large.bin') {
            $blocked = [IO.File]::Open("$many/$name", 'Open', 'Read', 'None')
            try {
                foreach ($path in $many, "$many/$name") {
                    $null = Invoke-KramTest @('pack', $path, "$root/busy.krm") 1
                }
            } finally { $blocked.Dispose() }
        }
        if (Test-Path "$root/busy.krm") { throw 'Unreadable files produced an archive' }
        # Stop each packer once it writes. Windows then removes what it wrote.
        $killed = New-Item -ItemType Directory -Path "$root/killed"
        foreach ($ext in 'krm','zip','rar','arj','iso') {
            $archive = "$killed/many.$ext"
            $process = Start-Process $exe 'pack', "`"$many`"", "`"$archive`"", '--mode', 'max' -NoNewWindow -PassThru -RedirectStandardOutput NUL
            while (!$process.HasExited -and !$killed.GetFiles('.kram-*')) { }
            $process.Kill()
            $process.WaitForExit()
            # A virus scanner can hold on to a deleted file for a moment.
            foreach ($try in 1..50) {
                $left = $killed.GetFiles('.kram-*')
                if (!$left) { break }
                Start-Sleep -Milliseconds 100
            }
            if ($left) { throw "A killed run left $left behind" }
            # Only a run that was too fast to stop may have an archive.
            if (Test-Path $archive) { Invoke-KramTest @('verify', $archive) }
        }
    }
    Invoke-KramTest @('pack', $many, "$root/many.iso")
    Invoke-KramTest @('unpack', "$root/many.iso", "$root/iso-many")
    foreach ($name in 'large.bin','99.txt','tail.txt') {
        Assert-SameFile "$many/$name" "$root/iso-many/$name"
    }
    Remove-Item -LiteralPath "$root/many.iso", "$root/iso-many/large.bin"
    Invoke-KramTest @('pack', $many, "$root/blocks.krm", '--mode', 'fast')
    Invoke-KramTest @('unpack', "$root/blocks.krm", "$root/blocks")
    Assert-SameFile "$many/large.bin" "$root/blocks/large.bin"
    Assert-SameFile "$many/99.txt" "$root/blocks/99.txt"
    Assert-SameFile "$many/tail.txt" "$root/blocks/tail.txt"

    # A ~ in any name makes KRAM restore a large archive one file at a time.
    # A conversion has to find the same bytes that way.
    $single = "$root/single"
    New-Item -ItemType Directory -Path $single | Out-Null
    foreach ($name in 'first.txt','~open.txt','last.txt') {
        [IO.File]::WriteAllText("$single/$name", "text of $name")
    }
    $file = [IO.File]::Open("$single/large.bin", [IO.FileMode]::CreateNew)
    try { $file.SetLength(65MB) } finally { $file.Dispose() }
    Invoke-KramTest @('pack', $single, "$root/single.krm", '--mode', 'fast')
    Invoke-KramTest @('convert', "$root/single.krm", "$root/single.zip", '--mode', 'fast')
    Invoke-KramTest @('convert', "$root/single.zip", "$root/single-back.krm", '--mode', 'fast')
    Assert-SameFile "$root/single.krm" "$root/single-back.krm"

    if ($Neural) {
        $text = "$root/README.md"
        Copy-Item -LiteralPath (Join-Path (Split-Path $PSScriptRoot) 'README.md') -Destination $text
        Invoke-KramTest @('pack', $text, "$root/max.krm", '--mode', 'max')
        $packed = Invoke-KramTest @('pack', $text, "$root/neural.krm", '--mode', 'neural')
        $packed
        if ((Invoke-KramTest @('info', "$root/neural.krm")) -notmatch 'NeuralGPU') {
            throw 'GPU codec was not exercised'
        }
        if ($packed -notmatch 'compatible NVIDIA GPU') { throw 'Missing neural recovery warning' }
        if ([regex]::Matches($packed, '\[KRAM Neural DEC\]').Count -ne 1) {
            throw 'Expected exactly one full decode when checking the saved neural block'
        }
        if ((Get-Item "$root/neural.krm").Length -ge (Get-Item "$root/max.krm").Length) {
            throw 'Neural output should be smaller than Max for this single text block'
        }
        Invoke-KramTest @('unpack', "$root/neural.krm", "$root/gpu")
        Assert-SameFile $text "$root/gpu/README.md"
        $savedHome = $env:HOME
        $savedProfile = $env:USERPROFILE
        try {
            $env:HOME = $env:USERPROFILE = $root
            $failure = Invoke-KramTest @('unpack', "$root/neural.krm", "$root/no-model") 1
            if ($failure -notmatch 'matching model' -or (Test-Path "$root/no-model/README.md")) {
                throw 'Missing model should produce a clear error and no partial file'
            }
            Invoke-KramTest @('unpack', "$root/max.krm", "$root/cpu")
            Assert-SameFile $text "$root/cpu/README.md"
            Invoke-KramTest @('pack', $text, "$root/cpu-only.krm", '--mode', 'neural')
            if ((Invoke-KramTest @('info', "$root/cpu-only.krm")) -match 'NeuralGPU') {
                throw 'Neural mode should keep the CPU result when the model is unavailable'
            }
            Invoke-KramTest @('unpack', "$root/cpu-only.krm", "$root/fallback")
            Assert-SameFile $text "$root/fallback/README.md"
        } finally {
            $env:HOME = $savedHome
            $env:USERPROFILE = $savedProfile
        }
    }
    if (Get-ChildItem $root -Force -File -Recurse -Filter '.kram-*') { throw 'Temporary files left behind' }
    'All archive regression checks passed.'
} finally {
    $resolved = (Resolve-Path -LiteralPath $root).Path
    if ($resolved -eq $root -and (Split-Path $resolved -Leaf) -match '^kram-test-[0-9a-f]{32}$') {
        Remove-Item -LiteralPath $resolved -Force -Recurse
    }
}
