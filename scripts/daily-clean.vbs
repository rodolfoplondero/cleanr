' Launches daily-clean.ps1 with no window at all (window style 0). Used by the
' "cleanr daily clean" scheduled task; powershell.exe -WindowStyle Hidden still flashes a console.
Set shell = CreateObject("WScript.Shell")
folder = CreateObject("Scripting.FileSystemObject").GetParentFolderName(WScript.ScriptFullName)
shell.Run "powershell.exe -NoProfile -ExecutionPolicy Bypass -File """ & folder & "\daily-clean.ps1""", 0, True
