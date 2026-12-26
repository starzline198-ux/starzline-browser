# Builds everything and produces dist\Starzline-Setup-<version>.exe
$ErrorActionPreference = 'Stop'; Set-Location (Join-Path $PSScriptRoot '..')
$version = (Select-String -Path src/rust/Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
function Step($what, [scriptblock]$run) { Write-Host $what; & $run; if ($LASTEXITCODE) { throw "$what failed" } }
Step 'Pages' { npx tsc -p src/web/tsconfig.json }
$env:RUSTUP_HOME = "$PWD/.tools/rustup"; $env:CARGO_HOME = "$PWD/.tools/cargo"; $env:PATH = "$PWD/.tools/binutils;$env:PATH"
Step 'Program' { & .tools/cargo/bin/cargo.exe build --release --locked --manifest-path src/rust/Cargo.toml -q }
Step 'Installer' { & .tools/inno/ISCC.exe /Qp "/DVersion=$version" installer/starzline.iss }
$f = Get-Item "dist/Starzline-Setup-$version.exe"; "{0}  {1:0.0} MB  SHA256 {2}" -f $f.FullName, ($f.Length / 1MB), (Get-FileHash $f).Hash
