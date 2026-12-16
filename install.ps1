# Installs the latest Glance release on Windows.
#   irm https://raw.githubusercontent.com/bengeos/glance/main/install.ps1 | iex
$ErrorActionPreference = "Stop"

$repo = "bengeos/glance"
# The latest release's tag, read from where the releases/latest page redirects.
# The GitHub API is not used: it allows only 60 requests an hour per IP
# address, which shared networks run out of.
$request = [System.Net.WebRequest]::Create("https://github.com/$repo/releases/latest")
$request.Method = "HEAD"
$response = $request.GetResponse()
$tag = $response.ResponseUri.Segments[-1]
$response.Close()
if ($tag -notlike "v*") { throw "glance: no published release found" }

$name = "Glance_$($tag.TrimStart('v'))_x64-setup.exe"
$url = "https://github.com/$repo/releases/download/$tag/$name"
$installer = Join-Path $env:TEMP $name
Write-Host "Downloading $url"
Invoke-WebRequest $url -OutFile $installer -UseBasicParsing

# /S runs the installer silently. Glance is not code-signed yet, so Windows
# may ask you to confirm.
Write-Host "Installing"
Start-Process -FilePath $installer -ArgumentList "/S" -Wait
Remove-Item $installer

Write-Host "Installed. Start Glance from the Start menu."
