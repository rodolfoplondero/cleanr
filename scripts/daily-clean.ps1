# Daily cleanup run by the "cleanr daily clean" scheduled task (17:00).
# Cleans every default target except browsers and the Recycle Bin. Apps that hold files open are never closed:
# their locked files are skipped. Output is appended to %LOCALAPPDATA%\cleanr\daily.log.
$exe = Join-Path $PSScriptRoot '..\dist\cleanr.exe'
$logDir = Join-Path $env:LOCALAPPDATA 'cleanr'
New-Item -ItemType Directory -Force $logDir | Out-Null
$log = Join-Path $logDir 'daily.log'
"=== $(Get-Date -Format s) ===" | Out-File -Append -Encoding utf8 $log
& $exe clean --all --except browsers,recyclebin --unattended --force 2>&1 | Out-File -Append -Encoding utf8 $log
