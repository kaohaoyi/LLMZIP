# LLMZIP Agent Automatic Installer for Windows PowerShell
$ErrorActionPreference = "Stop"

$Repo = "kaohaoyi/LLMZIP"
$InstallDir = if ($env:LLMZIP_INSTALL_DIR) { $env:LLMZIP_INSTALL_DIR } else { "$env:USERPROFILE\.local\bin" }

if (!(Test-Path $InstallDir)) {
    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
}

# Architecture detection
$Tag = if ($env:LLMZIP_VERSION) { $env:LLMZIP_VERSION } else { "v0.3.0" }
$Arch = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString().ToLower()
if ($Arch -eq "arm64" -or $env:PROCESSOR_ARCHITECTURE -eq "ARM64") {
    $TargetArch = "arm64"
} else {
    $TargetArch = "x64"
}
$PlatformName = "windows-$TargetArch"
$ZipName = "llmzip-$Tag-$PlatformName.zip"
$SumsName = "SHA256SUMS-$PlatformName.txt"

$BaseUrl = "https://github.com/$Repo/releases/download/$Tag"
$Url = "$BaseUrl/$ZipName"
$SumsUrl = "$BaseUrl/$SumsName"

$WorkDir = Join-Path $env:TEMP ("llmzip_install_" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $WorkDir -Force | Out-Null
$TempZip = Join-Path $WorkDir $ZipName
$TempSums = Join-Path $WorkDir $SumsName
$ExtractDir = Join-Path $WorkDir "extracted"

Write-Host "[*] Detected Windows Architecture: $TargetArch" -ForegroundColor Cyan
Write-Host "[*] Downloading LLMZIP ($ZipName) and $SumsName..." -ForegroundColor Cyan

try {
    try {
        Invoke-WebRequest -Uri $Url -OutFile $TempZip -UseBasicParsing
        Invoke-WebRequest -Uri $SumsUrl -OutFile $TempSums -UseBasicParsing
    } catch {
        Write-Warning "[!] Release binary or checksum download failed. Falling back to compiling via cargo git..."
        cargo install --git "https://github.com/$Repo.git" llmzip-cli --locked
        exit $LASTEXITCODE
    }

    Write-Host "[*] Verifying SHA-256 checksum..." -ForegroundColor Cyan
    $ExpectedLine = Get-Content -Path $TempSums | Where-Object { $_.TrimEnd() -match "  $([regex]::Escape($ZipName))$" } | Select-Object -First 1
    if (-not $ExpectedLine) {
        throw "Checksum entry for $ZipName not found in $SumsName."
    }
    $ExpectedHash = ($ExpectedLine.Trim() -split '\s+')[0].ToLower()
    $ActualHash = (Get-FileHash -Path $TempZip -Algorithm SHA256).Hash.ToLower()
    if ($ActualHash -ne $ExpectedHash) {
        throw "SHA-256 checksum mismatch for $ZipName! Expected: $ExpectedHash, Actual: $ActualHash"
    }

    Expand-Archive -Path $TempZip -DestinationPath $ExtractDir -Force
    Copy-Item -Path (Join-Path $ExtractDir "llmzip.exe") -Destination (Join-Path $InstallDir "llmzip.exe") -Force
    Write-Host "[✓] LLMZIP verified and installed successfully to $InstallDir\llmzip.exe" -ForegroundColor Green
} finally {
    Remove-Item -Path $WorkDir -Recurse -Force -ErrorAction SilentlyContinue
}

# Verify in PATH
$UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($UserPath -notlike "*$InstallDir*") {
    [Environment]::SetEnvironmentVariable("Path", "$UserPath;$InstallDir", "User")
    $env:Path = "$env:Path;$InstallDir"
    Write-Host "[i] Added $InstallDir to User PATH." -ForegroundColor Yellow
}
