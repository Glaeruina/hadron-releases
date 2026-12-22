#!/bin/sh
# 12.5, l'arcade (A3, EXP-073) : le relevé léger des écrans de l'arcade, en un seul passage de
# BizHawk, depuis les touches du pilote (teleport.sh avec HADRON_PLAY_ONLY=1, à lancer d'abord
# avec les mêmes jour et carte).
#
# Image : le film rejoué avec la seule sonde de l'arcade et les captures de ses écrans
# (arcade_screens.lua) : ni couverture, ni carnet du combat (règle du 2026-12-08 : ne relever que
# ce dont on a besoin ; 100 s pour 2 633 images, contre 338 s).
#
# Usage, depuis la racine du dépôt :
#   sh tools/bizhawk-lua/arcade_screens.sh <nom> [jour] [carte]     (défaut : jour 10, carte 35)
#   HADRON_ONE_HP : l'aide du combat, la même que celle du pilote (foe par défaut ; ours, none).
#   HADRON_PROBE="image,image" : l'état 2D de ces images du film (probe2d.lua), ses guets posés
#   seulement dans HADRON_WATCH="de-à,de-à" (images du film, depuis avant l'ouverture de l'écran).
#   HADRON_LIGHT : le script du relevé (arcade_screens.lua par défaut ; la survie :
#   HADRON_LIGHT=surv_screens.lua HADRON_SURVIVE_SHOTS=1, avec jour, carte et variables n=v en
#   arguments 2 à 4, carnet survive.log).
#   HADRON_SCENE : le préfixe des dossiers des états 2D (arcade par défaut ; la survie : stairs).
#   HADRON_SUB : le sous-dossier de sortie (min par défaut) ; HADRON_EVERY=0 : sans captures.
# Sortie : traces/teleport/<nom>/<sous-dossier>/ (arcade.log, screens.log, les captures,
# arcade_<image de l'émulateur>/ pour chaque état 2D).
name=$1; day=${2:-10}; map=${3:-35}; vars=${4:-}
root=$(pwd -W 2>/dev/null || pwd)
state="${HADRON_STATE:-$root/traces/story/day1/states/out/state_58000.State}"
out="traces/teleport/$name"
sub=${HADRON_SUB:-min}
frames=$(grep '^#;fin;' "$out/play/play.log" | tail -1 | cut -d';' -f3)
[ -n "$frames" ] || { echo "pilote sans fin : $out/play/play.log"; exit 1; }
rm -rf "$out/$sub" "$out/cfgmin"; mkdir -p "$out/$sub"
# Les dossiers des états 2D : le film part à l'image « F » de la téléportation.
free=$(grep '^F;' "$out/play/teleport.log" | cut -d';' -f2)
for n in $(echo "${HADRON_PROBE:-}" | tr ',' ' '); do mkdir -p "$out/$sub/${HADRON_SCENE:-arcade}_$((free + n))"; done
python -I tools/bizhawk-lua/mkconfig.py "$root/$out/cfgmin" empty >/dev/null || exit 1
t0=$(date +%s)
HADRON_OUT="$root/$out/$sub/" HADRON_DAY=$day HADRON_MAP=$map HADRON_VARS=$vars HADRON_POKE=${HADRON_POKE:-} \
  HADRON_NEXT="$root/tools/bizhawk-lua/npc_one_hp.lua" HADRON_ONE_HP=${HADRON_ONE_HP:-foe} \
  HADRON_SCRIPT=${HADRON_LIGHT:-arcade_screens.lua} HADRON_ARCADE_SHOTS=1 \
  HADRON_PROBE=${HADRON_PROBE:-} HADRON_WATCH=${HADRON_WATCH:-} \
  HADRON_KEYS="$root/$out/play/play.keys" HADRON_FRAMES=$frames HADRON_EVERY=${HADRON_EVERY:-1} \
  python -I "$root/tools/bizhawk-lua/emuhawk.py" 3600 "--config=$root/$out/cfgmin/config.ini" \
  "--load-state=$state" "--lua=$root/tools/bizhawk-lua/teleport.lua" "$root/rom/cra-usa.nds" >/dev/null 2>&1
echo "$name : $frames images, $(( $(date +%s) - t0 )) s ; $(ls "$out/$sub" | grep -c png) captures, $(cat "$out/$sub/arcade.log" "$out/$sub/survive.log" 2>/dev/null | grep -c .) lignes"
