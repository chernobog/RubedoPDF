$ErrorActionPreference = "Stop"

$RootDir = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
Set-Location $RootDir

$VersionLine = (Select-String -Path "Cargo.toml" -Pattern '^version = "([^"]+)"' | Select-Object -First 1)
$Version = $VersionLine.Matches[0].Groups[1].Value

$BinPath = "target\release\rubedopdf.exe"
$PdfiumPath = "pdfium.dll"

if (-not (Test-Path $BinPath) -or -not (Test-Path $PdfiumPath)) {
    throw "$BinPath and $PdfiumPath must exist. Run 'cargo build --release' first."
}

New-Item -ItemType Directory -Force -Path "dist" | Out-Null

# 1. Portable ZIP
$ZipStage = Join-Path $env:TEMP ("rubedopdf-zip-" + [guid]::NewGuid().ToString())
New-Item -ItemType Directory -Force -Path $ZipStage | Out-Null
Copy-Item $BinPath, $PdfiumPath, "LICENSE", "THIRD_PARTY_LICENSES.md" -Destination $ZipStage
$ZipOut = "dist\rubedopdf-$Version-windows-x86_64.zip"
if (Test-Path $ZipOut) { Remove-Item $ZipOut -Force }
Compress-Archive -Path "$ZipStage\*" -DestinationPath $ZipOut
Remove-Item $ZipStage -Recurse -Force
Write-Host "Built $ZipOut"

# 2. Inno Setup Installer (if iscc is available)
$Iscc = Get-Command iscc -ErrorAction SilentlyContinue
if ($Iscc) {
    & $Iscc.Source "/DMyAppVersion=$Version" "packaging\windows\rubedopdf.iss"
    Write-Host "Built Inno Setup installer in dist\"
} else {
    Write-Warning "Inno Setup (iscc) not found on PATH; skipping setup.exe."
}
