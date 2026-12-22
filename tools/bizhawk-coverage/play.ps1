# Une séance de jeu pour la carte de couverture (intermède, palier 6, pas 4) : BizHawk s'ouvre
# avec l'outil HadronCoverage, qui relève tout le code exécuté pendant que l'on joue
# normalement. On ferme BizHawk à la fin de la scène ; le relevé est dans
# traces/coverage/<scène>.log (remplacé si la scène existe déjà).
#
# La sauvegarde du jeu (NDS\SaveRAM\Custom Robo Arena (USA).SaveRAM et son .bak) est mise à
# l'abri avant la séance et remise après (2026-11-25, EXP-066 : BizHawk y écrit en fermant la
# puce de la sauvegarde d'état chargée, et l'entrée « Save » du jeu y écrit aussi). -KeepSave
# garde au contraire ce que la séance y a laissé.
#
# Usage, depuis la racine du dépôt :
#   powershell -ExecutionPolicy Bypass -File tools\bizhawk-coverage\play.ps1 aventure_ville
#   powershell -ExecutionPolicy Bypass -File tools\bizhawk-coverage\play.ps1 combat_vrai C:\Emulators\BizHawk\NDS\State\vrai-combat-depart.State
# Sans sauvegarde d'état, le jeu démarre depuis l'allumage (le démarrage fait partie de la scène).
param(
    [Parameter(Mandatory = $true)] [string] $Scene,
    [string] $State,
    [switch] $KeepSave
)
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$out = Join-Path $root 'traces\coverage'
New-Item -ItemType Directory -Force $out | Out-Null  # l'outil ne crée pas le dossier
$env:HADRON_COVERAGE = Join-Path $out $Scene

# La sauvegarde à l'abri : une copie de chaque fichier dans traces\coverage\<scène>.saveram\.
$save = 'C:\Emulators\BizHawk\NDS\SaveRAM\Custom Robo Arena (USA).SaveRAM'
$shelf = Join-Path $out "$Scene.saveram"
New-Item -ItemType Directory -Force $shelf | Out-Null
$kept = @()
foreach ($file in @($save, "$save.bak")) {
    if (Test-Path -LiteralPath $file) {
        Copy-Item -LiteralPath $file -Destination $shelf -Force
        $kept += $file
    }
}
"Sauvegarde mise à l'abri dans $shelf"

$flags = @('--open-ext-tool-dll=HadronCoverage.dll')
if ($State) { $flags += "--load-state=$State" }
$flags += (Join-Path $root 'rom\cra-usa.nds')
# -Wait : un programme à fenêtre ne fait pas attendre PowerShell sans lui.
Start-Process -FilePath 'C:\Emulators\BizHawk\EmuHawk.exe' -ArgumentList $flags -Wait
"Relevé : $($env:HADRON_COVERAGE).log"

if ($KeepSave) {
    "Sauvegarde laissée telle que la séance l'a laissée (-KeepSave) ; l'ancienne est dans $shelf"
} else {
    foreach ($file in $kept) {
        $copy = Join-Path $shelf (Split-Path -Leaf $file)
        Copy-Item -LiteralPath $copy -Destination $file -Force
        $same = (Get-FileHash -LiteralPath $copy).Hash -eq (Get-FileHash -LiteralPath $file).Hash
        "Remise : $(Split-Path -Leaf $file) ($(if ($same) { 'identique' } else { 'DIFFÉRENTE' }))"
    }
}
