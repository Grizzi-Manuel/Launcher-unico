#requires -Version 7.0
$ErrorActionPreference='Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
function Assert-NexusStep { if($LASTEXITCODE -ne 0){throw "Fase non riuscita, codice $LASTEXITCODE."} }
$version=(Get-Content package.json -Raw|ConvertFrom-Json).version
node scripts/verify.cjs
Assert-NexusStep
$cargoHome=if($env:CARGO_HOME){$env:CARGO_HOME}else{Join-Path $env:USERPROFILE '.cargo'}
$env:CARGO_ENCODED_RUSTFLAGS=@("--remap-path-prefix=$env:USERPROFILE=/profile","--remap-path-prefix=$cargoHome=/cargo","--remap-path-prefix=$($PWD.Path)=/nexus") -join [char]31
if ($env:NEXUS_NPM_CLI) { node $env:NEXUS_NPM_CLI run build } else { npm run build }
Assert-NexusStep
cargo test --locked --release --lib --features tauri/custom-protocol --manifest-path src-tauri/Cargo.toml
Assert-NexusStep
cargo build --locked --release --features tauri/custom-protocol --manifest-path src-tauri/Cargo.toml
Assert-NexusStep
$target=(cargo metadata --locked --manifest-path src-tauri/Cargo.toml --format-version 1 --no-deps|ConvertFrom-Json).target_directory
Assert-NexusStep
$release=Join-Path $target 'release'
$loader=Join-Path $release 'WebView2Loader.dll'
$exe=Join-Path $release 'nexus-launcher.exe'
$bundle=@{useLocalToolsDir=$true}
$inputs=@($exe)
if(Test-Path -LiteralPath $loader){
    $bundle.resources=@{}
    $bundle.resources[$loader]='WebView2Loader.dll'
    $inputs+=$loader
}
$folder=(New-Item -ItemType Directory -Force -Path "outputs/$version").FullName
$config=Join-Path $folder 'bundle-local.json'
@{bundle=$bundle}|ConvertTo-Json -Depth 6 |Set-Content -LiteralPath $config -Encoding utf8NoBOM
$hash=(Get-FileHash $exe).Hash
node scripts/verify.cjs @inputs
Assert-NexusStep
node node_modules/@tauri-apps/cli/tauri.js bundle --ci --bundles nsis --config $config --no-binary-patching
Assert-NexusStep
$nsis=Join-Path $release "bundle/nsis/Nexus Launcher_${version}_x64-setup.exe"
if(!(Test-Path -LiteralPath $nsis) -or (Get-FileHash $exe).Hash -ne $hash){throw 'Pacchetto non verificato.'}
$dir=Join-Path $folder ("staging-"+[guid]::NewGuid().ToString('N'))
$portable=Join-Path $dir "Nexus-$version-portatile"
New-Item -ItemType Directory -Path "$portable/portable-data" |Out-Null
Copy-Item -LiteralPath $inputs -Destination $portable
'Lascia questa cartella accanto al programma. Dopo il primo utilizzo contiene dati personali. Non condividerla.' | Set-Content -LiteralPath "$portable/portable-data/README.txt" -Encoding utf8NoBOM
Copy-Item -LiteralPath 'README.md' -Destination "$portable/LEGGIMI.md"
$setup=Join-Path $folder "Nexus-Launcher-$version-Setup-x64.exe"
Copy-Item -LiteralPath $nsis -Destination $setup -Force
node scripts/verify.cjs $setup "$portable/LEGGIMI.md" "$portable/portable-data/README.txt"
Assert-NexusStep
$zip=Join-Path $folder "Nexus-$version-portatile.zip"
tar.exe -a -c -f $zip -C $dir "Nexus-$version-portatile"
Assert-NexusStep
$entries=tar.exe -tf $zip
Assert-NexusStep
if(($entries | Where-Object {$_ -notmatch '/$'}).Count -ne ($inputs.Length+2)){throw 'File inattesi nella portatile.'}
Get-FileHash -LiteralPath $setup,$zip | Format-Table Hash,Path
