#!/bin/sh
# 12.5, l'arcade (EXP-073) : le son d'une scène téléportée, rejouée depuis les touches du pilote
# avec le micro du son (l'outil HadronSound), sans capture : un passage léger, à lancer après
# teleport.sh avec les mêmes jour, carte et HADRON_ONE_HP.
#
# Image : le même film, mais on n'écoute que ce que le jeu demande à sa sono (musiques, pile,
# jeux de sons, sons communs), ligne par ligne.
#
# Usage, depuis la racine du dépôt (dotnet build tools/bizhawk-sound -c Release avant) :
#   sh tools/bizhawk-lua/teleport_sound.sh <nom> <jour> <carte> [variables du script, comme teleport.sh]
# Sortie : traces/sound_screens/<nom>/sound.log (lignes s… : image de l'émulateur en 3e champ ;
# le film part à l'image « F » de traces/teleport/<nom>/play/teleport.log).
name=$1; day=$2; map=$3; vars=$4
root=$(pwd -W 2>/dev/null || pwd)
state="${HADRON_STATE:-$root/traces/story/day1/states/out/state_58000.State}"
film="traces/teleport/$name"
out="traces/sound_screens/$name"
frames=$(grep '^#;fin;' "$film/play/play.log" | tail -1 | cut -d';' -f3)
[ -n "$frames" ] || { echo "pilote sans fin : $film/play/play.log"; exit 1; }
rm -rf "$out"; mkdir -p "$out"
python -I tools/bizhawk-lua/mkconfig.py "$root/$out/cfg" sound empty >/dev/null || exit 1
t0=$(date +%s)
HADRON_OUT="$root/$out/" HADRON_DAY=$day HADRON_MAP=$map HADRON_VARS=$vars HADRON_POKE=${HADRON_POKE:-} \
  HADRON_NEXT="$root/tools/bizhawk-lua/npc_one_hp.lua" HADRON_ONE_HP=${HADRON_ONE_HP:-foe} \
  HADRON_SCRIPT=screens.lua HADRON_KEYS="$root/$film/play/play.keys" HADRON_FRAMES=$frames \
  HADRON_EVERY=0 HADRON_SOUND="$root/$out/sound.log" HADRON_SOUND_SCENE=$name \
  python -I "$root/tools/bizhawk-lua/emuhawk.py" 3600 "--config=$root/$out/cfg/config.ini" \
  --open-ext-tool-dll=HadronSound.dll \
  "--load-state=$state" "--lua=$root/tools/bizhawk-lua/teleport.lua" "$root/rom/cra-usa.nds" >/dev/null 2>&1
# Le juge ne lit que les demandes (lignes s…) : le reste du carnet (l'état de la puce son à
# chaque image, ≈ 25 Ko par image) est retiré.
grep '^s' "$out/sound.log" > "$out/sound.s" && mv "$out/sound.s" "$out/sound.log"
echo "$name : $frames images, $(( $(date +%s) - t0 )) s ; $(grep -c '^s' "$out/sound.log") demandes de son"
