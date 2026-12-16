# Installs the latest Glance release on Windows.
#   irm https://raw.githubusercontent.com/bengeos/glance/main/install.ps1 | iex
$ErrorActionPreference = "Stop"

$repo = "bengeos/glance"
$release = Invoke-RestMethod "https://api.github.com/repos/$repo/releases/latest"
$asset = $release.assets | Where-Object { $_.name -like "*-setup.exe" } | Select-Object -First 1
if (-not $asset) { throw "glance: no Windows installer found in the latest release" }

$installer = Join-Path $env:TEMP $asset.name
Write-Host "Downloading $($asset.browser_download_url)"
Invoke-WebRequest $asset.browser_download_url -OutFile $installer

# /S runs the installer silently. Glance is not code-signed yet, so Windows
# may ask you to confirm.
Write-Host "Installing"
Start-Process -FilePath $installer -ArgumentList "/S" -Wait
Remove-Item $installer

Write-Host "Installed. Start Glance from the Start menu."
