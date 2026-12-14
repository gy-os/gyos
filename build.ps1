param([switch]$WslRoot)
# The current release is packaged as a live system.
& "$PSScriptRoot/iso.ps1" -WslRoot:$WslRoot
