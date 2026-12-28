param(
    [string]$Version = "",
    [string]$Flavor = "",
    [string]$Binary = "target/release/atelier-app.exe",
    [string]$OutDir = "dist"
)

$ErrorActionPreference = "Stop"

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
if ([string]::IsNullOrWhiteSpace($Version)) {
    $CargoToml = Get-Content (Join-Path $RepoRoot "Cargo.toml") -Raw
    if ($CargoToml -match '(?m)^version\s*=\s*"([^"]+)"') {
        $Version = $Matches[1]
    } else {
        throw "Could not determine workspace version from Cargo.toml"
    }
}

$ResolvedBinary = if ([System.IO.Path]::IsPathRooted($Binary)) { $Binary } else { Join-Path $RepoRoot $Binary }
if (-not (Test-Path $ResolvedBinary)) {
    throw "Release binary not found at: $ResolvedBinary"
}

$ResolvedOut = if ([System.IO.Path]::IsPathRooted($OutDir)) { $OutDir } else { Join-Path $RepoRoot $OutDir }
New-Item -ItemType Directory -Force -Path $ResolvedOut | Out-Null

$Suffix = if ([string]::IsNullOrWhiteSpace($Flavor)) { "" } else { "-$Flavor" }
$BaseName = "rpg-atelier-$Version$Suffix-windows-x86_64"
$StageDir = Join-Path $ResolvedOut "$BaseName-stage"
if (Test-Path $StageDir) {
    Remove-Item -Recurse -Force $StageDir
}
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null

$IconPath = Join-Path $RepoRoot "packaging/icons/rpg-atelier.ico"
Copy-Item $ResolvedBinary (Join-Path $StageDir "atelier-app.exe")
Copy-Item $IconPath (Join-Path $StageDir "rpg-atelier.ico")
Copy-Item (Join-Path $RepoRoot "README.md") (Join-Path $StageDir "README.md")
Copy-Item (Join-Path $RepoRoot "LICENSE-MIT") (Join-Path $StageDir "LICENSE-MIT")
Copy-Item (Join-Path $RepoRoot "LICENSE-APACHE") (Join-Path $StageDir "LICENSE-APACHE")

$ZipPath = Join-Path $ResolvedOut "$BaseName.zip"
if (Test-Path $ZipPath) {
    Remove-Item -Force $ZipPath
}
Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $ZipPath -CompressionLevel Optimal
Remove-Item -Recurse -Force $StageDir

$Makensis = (Get-Command makensis -ErrorAction SilentlyContinue).Source
if (-not $Makensis) {
    $FallbackNsis = "C:\Program Files (x86)\NSIS\makensis.exe"
    if (Test-Path $FallbackNsis) {
        $Makensis = $FallbackNsis
    } else {
        throw "makensis not found on PATH or at $FallbackNsis"
    }
}

$InstallerPath = Join-Path $ResolvedOut "$BaseName-setup.exe"
$NsiScript = Join-Path $RepoRoot "packaging/windows/installer.nsi"
& $Makensis `
    "/DAPP_VERSION=$Version" `
    "/DBINARY_PATH=$ResolvedBinary" `
    "/DICON_PATH=$IconPath" `
    "/DOUT_FILE=$InstallerPath" `
    $NsiScript
if ($LASTEXITCODE -ne 0) {
    throw "makensis failed with exit code $LASTEXITCODE"
}

$ChecksumFile = Join-Path $ResolvedOut "SHA256SUMS-windows-x86_64.txt"
$Lines = foreach ($Artifact in @($ZipPath, $InstallerPath)) {
    $Hash = (Get-FileHash -Algorithm SHA256 -Path $Artifact).Hash.ToLowerInvariant()
    $Name = [System.IO.Path]::GetFileName($Artifact)
    "$Hash  $Name"
}
$Lines | Set-Content -Encoding ascii -Path $ChecksumFile

Write-Host "Packaged:"
Write-Host "  $ZipPath"
Write-Host "  $InstallerPath"
Write-Host "  $ChecksumFile"
