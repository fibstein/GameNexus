# Downloads pinned third-party tools into .tools/ and verifies SHA-256. Windows only.
# Hashes were recorded on first download (trust-on-first-use; upstream does not publish checksums
# for these assets). Any mismatch aborts.
$ErrorActionPreference = 'Stop'
$root = Join-Path $PSScriptRoot '..\.tools'
New-Item -ItemType Directory -Force -Path $root | Out-Null

$tools = @(
  @{ Name = 'ludusavi-v0.31.0-win64.zip'; Url = 'https://github.com/mtkennerly/ludusavi/releases/download/v0.31.0/ludusavi-v0.31.0-win64.zip'; Sha256 = 'f47a8ad8c708f01d2eb124704973beffab205e292f5287a10fc4a101f8d68706' },
  @{ Name = 'PresentMon-2.3.1-x64.exe';   Url = 'https://github.com/GameTechDev/PresentMon/releases/download/v2.3.1/PresentMon-2.3.1-x64.exe'; Sha256 = '364e5d98d4d134bd54dd25c22ed2ca2f4883f8bc3ed6502bee0c151e3436d30c' }
)

foreach ($t in $tools) {
  $path = Join-Path $root $t.Name
  if (-not (Test-Path $path)) {
    Invoke-WebRequest -Uri $t.Url -OutFile $path -UseBasicParsing
  }
  $actual = (Get-FileHash -Algorithm SHA256 $path).Hash.ToLowerInvariant()
  if ($actual -ne $t.Sha256) {
    Remove-Item $path
    throw "SHA-256 mismatch for $($t.Name): expected $($t.Sha256), got $actual"
  }
  Write-Host "verified $($t.Name)"
}
Expand-Archive -Force -Path (Join-Path $root 'ludusavi-v0.31.0-win64.zip') -DestinationPath (Join-Path $root 'ludusavi')
Write-Host "ludusavi: $(Join-Path $root 'ludusavi\ludusavi.exe')"
Write-Host "presentmon: $(Join-Path $root 'PresentMon-2.3.1-x64.exe')"
