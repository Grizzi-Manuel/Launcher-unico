#requires -Version 7.0
param([Parameter(Mandatory)][string]$Message)
$ErrorActionPreference='Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
function Assert-NexusPublish {if($LASTEXITCODE -ne 0){throw "Pubblicazione interrotta, codice $LASTEXITCODE."}}
$repo='Grizzi-Manuel/Launcher-unico'
if((git branch --show-current) -ne 'main' -or (git remote get-url --push origin) -ne "https://github.com/$repo.git"){throw "Verifica main e origin."}
$canPush=gh api "repos/$repo" --jq '.permissions.push'
Assert-NexusPublish
if($canPush -ne "true"){throw "Accesso in scrittura mancante."}
git diff --exit-code --quiet
Assert-NexusPublish
git diff --cached --quiet
if($LASTEXITCODE -ne 1){throw "Aggiungi all'indice solo i file revisionati."}
$version=(Get-Content package.json -Raw|ConvertFrom-Json).version
$tag="v$version"
$remote=git ls-remote --tags origin "refs/tags/$tag"
Assert-NexusPublish
if($remote){throw 'Versione già presente, non verrà modificata.'}
& ./scripts/build.ps1
git diff --exit-code --quiet
Assert-NexusPublish
git commit -m $Message
Assert-NexusPublish
git tag $tag
Assert-NexusPublish
git push --atomic origin main "refs/tags/$tag"
Assert-NexusPublish
gh release create $tag --repo $repo --verify-tag --title "Nexus Launcher $version" --notes $Message "outputs/$version/Nexus-Launcher-$version-Setup-x64.exe" "outputs/$version/Nexus-$version-portatile.zip"
Assert-NexusPublish
gh release view $tag --repo $repo --json url,assets --jq '{url:.url,files:[.assets[].name]}'
Assert-NexusPublish
