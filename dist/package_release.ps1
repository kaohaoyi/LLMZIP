$ErrorActionPreference = "Stop"

$distDir = "e:\Dev\AI\LLMZIP\dist"
$pkgDir = Join-Path $distDir "bundle_v0.3.0"
$zipPath = Join-Path $distDir "llmzip-v0.3.0-windows-x86_64.zip"

if (Test-Path $pkgDir) { Remove-Item -Recurse -Force $pkgDir }
if (Test-Path $zipPath) { Remove-Item -Force $zipPath }

New-Item -ItemType Directory -Force -Path $pkgDir | Out-Null

Copy-Item "e:\Dev\AI\LLMZIP\target\release\llmzip.exe" -Destination $pkgDir
Copy-Item "e:\Dev\AI\LLMZIP\target\release\llmzip_ffi.dll" -Destination $pkgDir
Copy-Item "e:\Dev\AI\LLMZIP\include\llmzip.h" -Destination $pkgDir
Copy-Item "e:\Dev\AI\LLMZIP\specs\architectures.toml" -Destination $pkgDir
Copy-Item "e:\Dev\AI\LLMZIP\README.md" -Destination $pkgDir

Compress-Archive -Path "$pkgDir\*" -DestinationPath $zipPath -Force

$hashes = Get-FileHash -Algorithm SHA256 @(
    $zipPath,
    "e:\Dev\AI\LLMZIP\target\release\llmzip.exe",
    "e:\Dev\AI\LLMZIP\target\release\llmzip_ffi.dll"
)

$sumLines = $hashes | ForEach-Object { "$($_.Hash.ToLower())  $([System.IO.Path]::GetFileName($_.Path))" }
[System.IO.File]::WriteAllText((Join-Path $distDir "SHA256SUMS.txt"), (($sumLines -join "`n") + "`n"), (New-Object System.Text.UTF8Encoding $false))
Write-Host "Bundle created successfully."
