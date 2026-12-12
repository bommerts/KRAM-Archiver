# Run from PowerShell 7 after building. -Large also writes and checks a 4 GiB file.
param([switch]$Large, [switch]$Neural)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$exe = Join-Path (Split-Path $PSScriptRoot) $(if ($IsWindows) { 'kram.exe' } else { 'kram' })
$temp = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$root = Join-Path $temp ("kram-test-" + [guid]::NewGuid().ToString('N'))
$src = Join-Path $root 'source'

function Invoke-KramTest([string[]]$Arguments, [int]$Expected = 0) {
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
    foreach ($ext in 'kram','zip','rar','arj') {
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
        $null = Invoke-KramTest @('verify', $short) 1
    }
    # A RAR4 signature, valid main header and end header, then the same archive without its end.
    $rar4 = [Convert]::FromBase64String("UmFyIRoHAM+QcwAADQAAAAAAAAAEsHsAAAcA")
    [IO.File]::WriteAllBytes("$root/v4.rar", $rar4)
    $null = Invoke-KramTest @('verify', "$root/v4.rar")
    [IO.File]::WriteAllBytes("$root/v4.rar", $rar4[0..($rar4.Length-8)])
    $null = Invoke-KramTest @('verify', "$root/v4.rar") 1

    $savedTmp = $env:TMP
    $savedTmpDir = $env:TMPDIR
    try {
        $env:TMP = $env:TMPDIR = $root
        Invoke-KramTest @('convert', "$root/sample.zip", "$root/converted.krm", '--mode', 'max')
        if (Get-ChildItem $root -Directory -Filter 'kram_conv_*') { throw 'Conversion left files behind' }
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

    $many = "$root/many"
    New-Item -ItemType Directory -Path $many | Out-Null
    foreach ($i in 1..300) { [IO.File]::WriteAllText("$many/$i.txt", "item $i") }
    Invoke-KramTest @('pack', $many, "$root/many.krm", '--mode', 'fast')
    Invoke-KramTest @('unpack', "$root/many.krm", "$root/restored")
    if (@(Get-ChildItem "$root/restored" -File).Count -ne 300) { throw 'Missing files' }

    $size = if ($Large) { 4GB + 12345 } else { 65MB + 12345 }
    $file = [IO.File]::Open("$many/large.bin", [IO.FileMode]::CreateNew)
    try {
        $file.WriteByte(11)
        $file.Position = $size
        $file.WriteByte(42)
    } finally { $file.Dispose() }
    $inputPath = if ($Large) { "$many/large.bin" } else { $many }
    Invoke-KramTest @('pack', $inputPath, "$root/blocks.krm", '--mode', 'fast')
    Invoke-KramTest @('unpack', "$root/blocks.krm", "$root/blocks")
    Assert-SameFile "$many/large.bin" "$root/blocks/large.bin"
    if (!$Large) { Assert-SameFile "$many/99.txt" "$root/blocks/99.txt" }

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
