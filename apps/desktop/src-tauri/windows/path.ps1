# Adds a folder to the user's PATH, or removes it. Not done by the installer's own
# script language, which would cut off a long PATH.
param([ValidateSet("add", "remove")][string]$Action, [string]$Folder)
$ErrorActionPreference = "Stop"

$key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Environment", $true)
# Without expanding, so that entries such as %USERPROFILE%\bin stay as they are.
$path = [string]$key.GetValue("Path", "", "DoNotExpandEnvironmentNames")
$others = @($path -split ";" | Where-Object { $_ -and $_.TrimEnd("\") -ne $Folder.TrimEnd("\") })
$entries = if ($Action -eq "add") { $others + $Folder } else { $others }
$key.SetValue("Path", ($entries -join ";"), "ExpandString")
$key.Close()

# Changing any variable this way tells running programs to read them again.
[Environment]::SetEnvironmentVariable("PLAINVIEW_INSTALLER", $null, "User")
