# Builds everything and produces dist\Starzline-Setup-<version>.exe
$ErrorActionPreference = 'Stop'; Set-Location (Join-Path $PSScriptRoot '..')
$version = ([xml](Get-Content src/Starzline/Starzline.csproj)).SelectSingleNode('//Version').InnerText
function Step($what, [scriptblock]$run) { Write-Host $what; & $run; if ($LASTEXITCODE) { throw "$what failed" } }
Step 'Pages' { npx tsc -p src/web/tsconfig.json }
Step 'Program' { & .tools/dotnet/dotnet.exe build src/Starzline -c Release -v q -nologo --no-incremental }
Step 'Installer' { & .tools/inno/ISCC.exe /Qp "/DVersion=$version" installer/starzline.iss }
$f = Get-Item "dist/Starzline-Setup-$version.exe"; "{0}  {1:0.0} MB  SHA256 {2}" -f $f.FullName, ($f.Length / 1MB), (Get-FileHash $f).Hash
