# Fetches the build tools into .tools\ (nothing is installed on the PC).
$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'; Set-Location (Join-Path $PSScriptRoot '..'); New-Item -ItemType Directory -Force .tools | Out-Null
if (-not (Test-Path .tools/dotnet/dotnet.exe)) { Invoke-WebRequest https://dot.net/v1/dotnet-install.ps1 -OutFile .tools/dotnet-install.ps1 -UseBasicParsing; & .tools/dotnet-install.ps1 -Channel 10.0 -InstallDir .tools/dotnet -NoPath }
if (-not (Test-Path .tools/inno/ISCC.exe)) {
  $zip = Join-Path $env:TEMP 'starzline-inno.zip'; Invoke-WebRequest https://www.nuget.org/api/v2/package/Tools.InnoSetup/7.1.1 -OutFile $zip -UseBasicParsing; $x = Join-Path $env:TEMP ('starzline-inno-' + [guid]::NewGuid()); Expand-Archive $zip $x; New-Item -ItemType Directory -Force .tools/inno | Out-Null; Copy-Item "$x/tools/*" .tools/inno -Recurse -Force
  if ((Get-AuthenticodeSignature .tools/inno/ISCC.exe).Status -ne 'Valid') { throw 'The installer builder is not properly signed. Stopping.' }
}
'Ready.'
