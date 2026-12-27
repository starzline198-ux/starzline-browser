# Fetches the build tools into .tools\ (nothing is installed on the PC).
$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'; Set-Location (Join-Path $PSScriptRoot '..'); New-Item -ItemType Directory -Force .tools | Out-Null
$env:RUSTUP_HOME = "$PWD/.tools/rustup"; $env:CARGO_HOME = "$PWD/.tools/cargo"
if (-not (Test-Path .tools/cargo/bin/cargo.exe)) { $r = Join-Path $env:TEMP 'starzline-rustup-init.exe'; Invoke-WebRequest https://static.rust-lang.org/rustup/archive/1.29.4/x86_64-pc-windows-gnu/rustup-init.exe -OutFile $r -UseBasicParsing; if ((Get-FileHash $r).Hash -ne '3363F8D4543CB7FC4FCCD01ACFD3CAB48D17D6C2243E4FD8E8CC82DB71AD5DEF') { throw 'The Rust download is not what was expected. Stopping.' }; & $r -y --no-modify-path --default-host x86_64-pc-windows-gnu --default-toolchain 1.101.0-x86_64-pc-windows-gnu --profile minimal -c clippy; if ($LASTEXITCODE) { throw 'Rust could not be set up' } }
# Rust's GNU toolchain leaves out the assembler and the resource compiler
if (-not (Test-Path .tools/binutils/windres.exe)) {
  $w = Join-Path $env:TEMP 'starzline-w64devkit.7z.exe'; Invoke-WebRequest https://github.com/skeeto/w64devkit/releases/download/v2.12.1/w64devkit-x64-2.12.1.7z.exe -OutFile $w -UseBasicParsing
  if ((Get-FileHash $w).Hash -ne '4B83A2D99084CD47A63D7845CFCF6CB21423A2B941EF59F7B17D152D82E3333A') { throw 'The assembler download is not what was expected. Stopping.' }
  New-Item -ItemType Directory -Force .tools/binutils | Out-Null; & "$env:SystemRoot/System32/tar.exe" -xf $w -C .tools/binutils --strip-components 2 w64devkit/bin/as.exe w64devkit/bin/dlltool.exe w64devkit/bin/windres.exe; Remove-Item $w
}
if (-not (Test-Path .tools/inno/ISCC.exe)) {
  $zip = Join-Path $env:TEMP 'starzline-inno.zip'; Invoke-WebRequest https://www.nuget.org/api/v2/package/Tools.InnoSetup/7.1.1 -OutFile $zip -UseBasicParsing; $x = Join-Path $env:TEMP ('starzline-inno-' + [guid]::NewGuid()); Expand-Archive $zip $x; New-Item -ItemType Directory -Force .tools/inno | Out-Null; Copy-Item "$x/tools/*" .tools/inno -Recurse -Force
  $sig = Get-AuthenticodeSignature .tools/inno/ISCC.exe; if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'Pyrsys|Jordan Russell') { throw 'The installer builder is not properly signed. Stopping.' }
}
'Ready.'
