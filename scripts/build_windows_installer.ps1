param(
    [string]$Version,
    [ValidateSet('x86_64-pc-windows-gnu', 'x86_64-pc-windows-msvc')]
    [string]$Target = 'x86_64-pc-windows-gnu',
    [string]$FromBinary,
    [string]$BinarySha256,
    [switch]$Portable
)

$ErrorActionPreference = 'Stop'
$Root = Split-Path -Parent $PSScriptRoot
if ($PSBoundParameters.ContainsKey('FromBinary') -or $PSBoundParameters.ContainsKey('BinarySha256')) {
    if (-not $FromBinary -or $BinarySha256 -notmatch '^[0-9a-fA-F]{64}$') {
        throw 'Packaging-only mode requires both -FromBinary and a 64-digit -BinarySha256.'
    }
    $FromBinary = (Resolve-Path -LiteralPath $FromBinary).ProviderPath
}

function Assert-X64Executable([string]$Path) {
    $reader = [IO.BinaryReader]::new([IO.File]::OpenRead($Path))
    try {
        if ($reader.BaseStream.Length -ge 64 -and $reader.ReadUInt16() -eq 0x5a4d) {
            $reader.BaseStream.Position = 0x3c
            $header = $reader.ReadUInt32()
            if ($header -ge 64 -and $header -le $reader.BaseStream.Length - 26) {
                $reader.BaseStream.Position = $header
                if ($reader.ReadUInt32() -eq 0x4550 -and $reader.ReadUInt16() -eq 0x8664) {
                    $reader.BaseStream.Position = $header + 20
                    $optionalSize = $reader.ReadUInt16()
                    $characteristics = $reader.ReadUInt16()
                    if ($optionalSize -ge 2 -and $header + 24 + $optionalSize -le $reader.BaseStream.Length -and
                        ($characteristics -band 0x2002) -eq 2 -and $reader.ReadUInt16() -eq 0x20b) {
                        return
                    }
                }
            }
        }
        throw 'Expected a Windows x86_64 PE executable.'
    } finally {
        $reader.Dispose()
    }
}

Push-Location $Root
try {
    if ($FromBinary) {
        $Binary = $FromBinary
    } else {
        cargo build --release --locked --target $Target --bin entropy
        if ($LASTEXITCODE -ne 0) { throw "Cargo failed with exit code $LASTEXITCODE." }
        $TargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
        $Binary = Join-Path (Join-Path $TargetDir $Target) 'release/entropy.exe'
        $Binary = (Resolve-Path -LiteralPath $Binary).ProviderPath
    }
    $Digest = (Get-FileHash -LiteralPath $Binary -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($FromBinary -and $Digest -ne $BinarySha256) { throw "SHA-256 mismatch for $Binary" }
    Assert-X64Executable $Binary
    Write-Host "Windows executable: $Binary (SHA-256 $Digest)"

    if (-not $Version) {
        $Version = [Diagnostics.FileVersionInfo]::GetVersionInfo($Binary).ProductVersion
    }
    if ($Version -notmatch '^[0-9]+\.[0-9]+(?:\.[0-9]+)?$') {
        throw 'Pass -Version with the public version of the compiled executable.'
    }
    $Dist = Join-Path $Root 'dist'
    $Name = if ($Portable) { "entropy-v$Version-windows-x86_64.exe" } else { "entropy-setup-$Version.exe" }
    $Output = Join-Path $Dist $Name
    if (Test-Path -LiteralPath $Output) { throw "Refusing to overwrite $Output" }
    $Stage = Join-Path $Dist ('.windows-' + [Guid]::NewGuid().ToString('N'))
    [IO.Directory]::CreateDirectory($Stage) | Out-Null
    try {
        $Payload = Join-Path $Stage 'entropy.exe'
        Copy-Item -LiteralPath $Binary -Destination $Payload
        if ((Get-FileHash -LiteralPath $Payload -Algorithm SHA256).Hash -ne $Digest) {
            throw 'SHA-256 mismatch for staged Windows executable.'
        }
        if ($Portable) {
            $Artifact = $Payload
        } else {
            $Iscc = Get-Command ISCC.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
            if (-not $Iscc) {
                $Iscc = Get-Command iscc -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
            }
            if (-not $Iscc) { throw 'Inno Setup compiler (ISCC.exe) was not found in PATH.' }
            & $Iscc.Source "-dMyAppVersion=$Version" "-dMyAppBinary=$Payload" "-o$Stage" 'installer/entropy.iss'
            if ($LASTEXITCODE -ne 0) { throw "Inno Setup failed with exit code $LASTEXITCODE." }
            $Artifact = Join-Path $Stage $Name
        }
        [IO.File]::Move($Artifact, $Output)
        Write-Host "Built $Output"
    } finally {
        Remove-Item -LiteralPath $Stage -Recurse -Force
    }
} finally {
    Pop-Location
}
