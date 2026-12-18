$ErrorActionPreference = "Stop"

$distDir = $PSScriptRoot
$repoRoot = Split-Path -Parent $distDir
$version = "v0.3.0"
$bundleName = "bundle_$version"
$pkgDir = Join-Path $distDir $bundleName
$zipName = "llmzip-$version-windows-x86_64.zip"
$zipPath = Join-Path $distDir $zipName
$releaseDir = Join-Path $repoRoot "target\release"

if (Test-Path $pkgDir) { Remove-Item -Recurse -Force $pkgDir }
if (Test-Path $zipPath) { Remove-Item -Force $zipPath }

New-Item -ItemType Directory -Force -Path $pkgDir | Out-Null

Copy-Item (Join-Path $releaseDir "llmzip.exe") -Destination $pkgDir
Copy-Item (Join-Path $releaseDir "llmzip_ffi.dll") -Destination $pkgDir
Copy-Item (Join-Path $repoRoot "include\llmzip.h") -Destination $pkgDir
Copy-Item (Join-Path $repoRoot "specs\architectures.toml") -Destination $pkgDir
Copy-Item (Join-Path $repoRoot "README.md") -Destination $pkgDir

Compress-Archive -Path "$pkgDir\*" -DestinationPath $zipPath -Force

$targets = @(
    @{ Path = $zipPath; Rel = $zipName },
    @{ Path = (Join-Path $pkgDir "llmzip.exe"); Rel = "$bundleName/llmzip.exe" },
    @{ Path = (Join-Path $pkgDir "llmzip_ffi.dll"); Rel = "$bundleName/llmzip_ffi.dll" }
)

$sumLines = foreach ($t in $targets) {
    $h = (Get-FileHash -Algorithm SHA256 -Path $t.Path).Hash.ToLower()
    "$h  $($t.Rel)"
}
[System.IO.File]::WriteAllText((Join-Path $distDir "SHA256SUMS.txt"), (($sumLines -join "`n") + "`n"), (New-Object System.Text.UTF8Encoding $false))
Write-Host "Bundle created successfully."
