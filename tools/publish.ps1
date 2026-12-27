# Publishes a new version. Everyone who has Starzline is offered it the next time theirs looks, which is when it opens or within a day.
#   powershell -ExecutionPolicy Bypass -File tools\publish.ps1 -Version 1.0.1
# First write what changed in CHANGELOG.md, under a heading "## 1.0.1", run the tests, and commit your work.
param([Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version)
$ErrorActionPreference = 'Stop'; Set-Location (Join-Path $PSScriptRoot '..'); $repo = 'starzline198-ux/starzline-browser'; $utf8 = New-Object Text.UTF8Encoding $false
function Must($what) { if ($LASTEXITCODE) { throw "$what failed. Nothing was published." } }
if (git status --porcelain) { throw 'There are changes that are not committed yet.' }
$cargo = "$PWD\src\rust\Cargo.toml"; $lock = "$PWD\src\rust\Cargo.lock"; $was = [regex]::Match([IO.File]::ReadAllText($cargo), '(?m)^version = "(.+?)"').Groups[1].Value
if ([version]$Version -le [version]$was) { throw "The version has to go up. It is $was now." }
$log = [IO.File]::ReadAllText("$PWD\CHANGELOG.md", $utf8); $new = [regex]::Match($log, "(?ms)^## $([regex]::Escape($Version))\s*?\r?\n(.+?)(?=^## |\z)").Groups[1].Value.Trim(); if (-not $new) { throw "CHANGELOG.md has nothing under `"## $Version`" yet." }
[IO.File]::WriteAllText($cargo, ([regex]'(?m)^version = ".+?"').Replace([IO.File]::ReadAllText($cargo), "version = `"$Version`"", 1), $utf8)
[IO.File]::WriteAllText($lock, ([regex]'(?m)(^name = "starzline"\r?\nversion = )".+?"').Replace([IO.File]::ReadAllText($lock), "`$1`"$Version`"", 1), $utf8)
try {
  & powershell -NoProfile -ExecutionPolicy Bypass -File tools\release.ps1; Must 'Building'
  $setup = "dist\Starzline-Setup-$Version.exe"; $sum = (Get-FileHash $setup).Hash.ToLower(); $notes = "$PWD\dist\notes.md"
  [IO.File]::WriteAllText($notes, "$new`n`nAlready have Starzline? Choose **Update** when it offers. New here? Download ``Starzline-Setup-$Version.exe`` below.`n`nSHA-256: ``$sum```n", $utf8)
  Write-Host "`n$new`n"; if ((Read-Host "Publish Starzline $Version to everyone? Type yes") -ne 'yes') { throw 'Stopped. Nothing was published.' }
} catch { git checkout -- src/rust/Cargo.toml src/rust/Cargo.lock; throw }
git commit -qam "Starzline $Version"; Must 'Committing'; git tag -a "v$Version" -m "Starzline $Version"; Must 'Tagging'
git push origin "HEAD:main" "v$Version"; Must 'Pushing'
gh release create "v$Version" $setup dist\SHA256.txt dist\latest.json --repo $repo --verify-tag --latest --title "Starzline $Version" --notes-file $notes; if ($LASTEXITCODE) { throw "The code was pushed but the release was not made. Run the last command again." }
"Starzline $Version is out: https://github.com/$repo/releases/latest"
