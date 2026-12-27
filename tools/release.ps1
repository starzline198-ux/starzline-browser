# Builds everything and produces dist\Starzline-Setup-<version>.exe
$ErrorActionPreference = 'Stop'; Set-Location (Join-Path $PSScriptRoot '..')
$version = (Select-String -Path src/rust/Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
function Step($what, [scriptblock]$run) { Write-Host $what; & $run; if ($LASTEXITCODE) { throw "$what failed" } }
Step 'Pages' { npx --no-install tsc -p src/web/tsconfig.json }
$env:RUSTUP_HOME = "$PWD/.tools/rustup"; $env:CARGO_HOME = "$PWD/.tools/cargo"; $env:PATH = "$PWD/.tools/binutils;$env:PATH"; $env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$PWD=." + [char]0x1f + "--remap-path-prefix=$("$PWD".Replace('\', '/'))=."
Step 'Program' { & .tools/cargo/bin/cargo.exe build --release --locked --manifest-path src/rust/Cargo.toml -q }
Step 'Installer' { & .tools/inno/ISCC.exe /Qp "/DVersion=$version" installer/starzline.iss }
$f = Get-Item "dist/Starzline-Setup-$version.exe"; $sum = (Get-FileHash $f).Hash.ToLower(); [IO.File]::WriteAllText("$PWD/dist/SHA256.txt", "$sum  $($f.Name)`n"); "{0}  {1:0.0} MB  SHA256 {2}" -f $f.FullName, ($f.Length / 1MB), $sum
# the signed note that running copies look for
Step 'Signature' { node tools/update.mjs sign $f.FullName $version }
