# Installs plainview, or brings it up to date, on Windows:
#   irm https://plainview.ola.dev/install.ps1 | iex
& {
  $ErrorActionPreference = "Stop"
  $ProgressPreference = "SilentlyContinue" # It makes downloads slow in older versions.
  if (Get-Process plainview-app -ErrorAction SilentlyContinue) {
    # It may have unsaved changes, so closing it is up to you.
    throw "Close plainview first, and then run this again."
  }
  $release = Invoke-RestMethod "https://api.github.com/repos/korkje/plainview/releases/latest"
  $asset = $release.assets | Where-Object name -like "*_x64-setup.exe"
  $file = Join-Path ([IO.Path]::GetTempPath()) $asset.name
  try {
    "Downloading $($asset.name)"
    Invoke-WebRequest -UseBasicParsing $asset.browser_download_url -OutFile $file
    if ("sha256:" + (Get-FileHash $file -Algorithm SHA256).Hash -ne $asset.digest) { throw "The download is not what it should be." }
    $setup = Start-Process -Wait -PassThru $file /S
    if ($setup.ExitCode) { throw "The installer stopped with code $($setup.ExitCode)." }
  } finally {
    Remove-Item $file -ErrorAction SilentlyContinue
  }
  # For this terminal. New ones know it already.
  $folder = Join-Path $env:LOCALAPPDATA "Plainview"
  if ($env:Path -split ";" -notcontains $folder) { $env:Path += ";$folder" }
  "Installed plainview $($release.tag_name.TrimStart('v'))"
  "Type plainview in a terminal to look at the folder you are in."
}
