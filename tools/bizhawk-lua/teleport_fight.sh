#!/bin/sh
# 12.5 (EXP-073, les missions) : le relevé lourd d'une scène téléportée qui passe par un combat,
# rejouée depuis les touches du pilote (traces/teleport/<nom>/play/play.keys, écrites par
# teleport.sh, à lancer d'abord avec les mêmes jour, carte, variables et HADRON_POKE).
#
# Image : teleport.sh relève la carte et traverse le combat sans le noter. Ici, la même scène avec
# la chaîne complète de 11.4 (block_dump.lua → npc_film.lua → garage_film.lua, la carte comprise) :
# l'écran d'avant-combat (RQ, RT), la demande du match et le carnet du combat, les photos de la
# partie (blocks.log), une capture par image ; et, dans le même passage, la carte de couverture
# (outil HadronCoverage : traces/coverage/<nom>.log) et les états 2D (HADRON_PROBE=image,image…).
#
# Usage, depuis la racine du dépôt :
#   sh tools/bizhawk-lua/teleport_fight.sh <nom> <jour> <carte> [variables n=v,n=v]
#   HADRON_ONE_HP : l'aide du combat (foe par défaut, comme le pilote ; keep, none).
# Sortie : traces/teleport/<nom>/fight/.
name=$1; day=$2; map=$3; vars=${4:-}
root=$(pwd -W 2>/dev/null || pwd)
state="${HADRON_STATE:-$root/traces/story/day1/states/out/state_58000.State}"
out="traces/teleport/$name"
frames=$(grep '^#;fin;' "$out/play/play.log" | tail -1 | cut -d';' -f3)
[ -n "$frames" ] || { echo "pilote sans fin : $out/play/play.log"; exit 1; }
# Le combo demandé par la mission, lu par le pilote dans sa fiche (ligne MI de play.log ; vide : aucun).
goal=$(grep "^MI;" "$out/play/play.log" | tail -1 | cut -d";" -f9)
rm -rf "$out/fight" "$out/cfg3"; mkdir -p "$out/fight" traces/coverage
python -I tools/bizhawk-lua/mkconfig.py "$root/$out/cfg3" empty >/dev/null || exit 1
# Les dossiers des états 2D (garage_<image de l'émulateur>/, que probe2d.lua attend) : le film
# part à l'image « F » de la téléportation, la même aux deux passages.
free=$(grep '^F;' "$out/play/teleport.log" | cut -d';' -f2)
for n in $(echo "${HADRON_PROBE:-}" | tr ',' ' '); do mkdir -p "$out/fight/garage_$((free + n))"; done
# HADRON_NO_COVERAGE=1 (12.5, l'arcade) : sans la carte de couverture (un guet sur chaque
# instruction), quand les fonctions de la scène sont déjà relevées.
cov="--open-ext-tool-dll=HadronCoverage.dll"; [ "${HADRON_NO_COVERAGE:-}" = 1 ] && cov=""
t0=$(date +%s)
HADRON_OUT="$root/$out/fight/" HADRON_DAY=$day HADRON_MAP=$map HADRON_VARS=$vars HADRON_POKE=${HADRON_POKE:-} \
  HADRON_NEXT="$root/tools/bizhawk-lua/npc_one_hp.lua" HADRON_ONE_HP=${HADRON_ONE_HP:-foe} HADRON_COMBO_GOAL=$goal \
  HADRON_SCRIPT=teleport_releve.lua HADRON_FILM=npc_film.lua \
  HADRON_KEYS="$root/$out/play/play.keys" HADRON_FRAMES=$frames HADRON_EVERY=1 \
  HADRON_COVERAGE="$root/traces/coverage/$name" \
  python -I "$root/tools/bizhawk-lua/emuhawk.py" 3600 "--config=$root/$out/cfg3/config.ini" \
  "--load-state=$state" $cov \
  "--lua=$root/tools/bizhawk-lua/teleport.lua" "$root/rom/cra-usa.nds" >/dev/null 2>&1
echo "$name : $frames images, $(( $(date +%s) - t0 )) s ; $(grep -c '^SC' "$out/fight/npc_film.log") commandes"
