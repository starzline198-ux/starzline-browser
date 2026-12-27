# Puts Starzline Files where it can stay, with a desktop and a Start menu shortcut. Nothing outside this person's own account is touched.
# usage: install-files.ps1 [-Exe <built exe>] [-Default]    or    install-files.ps1 -Remove
param([string]$Exe = "$PSScriptRoot\..\src\rust\target\release\StarzlineFiles.exe", [switch]$Default, [switch]$Remove)
$ErrorActionPreference = 'Stop'; $dir = "$env:LOCALAPPDATA\Programs\Starzline Files"; $to = "$dir\StarzlineFiles.exe"
$links = "$([Environment]::GetFolderPath('Desktop'))\Starzline Files.lnk", "$([Environment]::GetFolderPath('Programs'))\Starzline Files.lnk"
if (Get-Process StarzlineFiles -ErrorAction SilentlyContinue | Where-Object Path -eq $to) { throw 'Starzline Files is open. Close it first.' }
if ($Remove) {
  # folders must go back to File Explorer before the program does, or nothing would open them
  if (Test-Path -LiteralPath $to) { $p = Start-Process $to '--undo-default' -Wait -PassThru; if ($p.ExitCode) { throw 'Folders could not be given back to File Explorer, so nothing was removed.' }; Remove-Item -LiteralPath $to }
  foreach ($l in $links) { if (Test-Path -LiteralPath $l) { Remove-Item -LiteralPath $l } }; 'Removed.'; return
}
New-Item -ItemType Directory -Force $dir | Out-Null; Get-ChildItem $dir -Filter 'StarzlineFiles.old-*.exe' | ForEach-Object { try { Remove-Item -LiteralPath $_.FullName } catch {} }
# Windows can hold on to a program's file for a while after it has closed. It can still be moved aside.
try { Copy-Item -LiteralPath $Exe $to -Force } catch { Rename-Item -LiteralPath $to "StarzlineFiles.old-$(Get-Date -Format yyyyMMddHHmmss).exe"; Copy-Item -LiteralPath $Exe $to }
if ((Get-FileHash $Exe).Hash -ne (Get-FileHash $to).Hash) { throw 'The copy is not the same as the original.' }
$s = New-Object -ComObject WScript.Shell; foreach ($l in $links) { $k = $s.CreateShortcut($l); $k.TargetPath = $to; $k.WorkingDirectory = $dir; $k.Description = 'Your files'; $k.Save() }
"Installed: $to"; if ($Default) { $p = Start-Process $to '--make-default' -Wait -PassThru; if ($p.ExitCode) { throw 'Folders still open in File Explorer.' }; 'Folders now open in Starzline Files.' }
