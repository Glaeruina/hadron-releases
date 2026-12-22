#!/bin/sh
# 12.5, M4 (EXP-073, les missions) : les graines du générateur commun d'une scène téléportée qui
# passe par un combat (rand_seed.lua), rejouée depuis les touches du pilote, sans capture : un
# passage léger (≈ 1 min), à lancer après teleport.sh avec les mêmes jour, carte, variables,
# HADRON_POKE et HADRON_ONE_HP.
#
# Image : après un combat, le jeu remélange son dé avec l'heure de la console
# (RandSeed(ReadTickCounter()), appelée depuis 0x02016E28) ; la pose de la scène de fin en sort.
# Cette heure ne se calcule pas : on la note.
#
# Usage, depuis la racine du dépôt :
#   sh tools/bizhawk-lua/teleport_seed.sh <nom> <jour> <carte> [variables n=v,n=v]
# Sortie : traces/teleport/<nom>/seed/rand_seed.log (lignes S : image, graine, appelant).
name=$1; day=$2; map=$3; vars=${4:-}
root=$(pwd -W 2>/dev/null || pwd)
state="${HADRON_STATE:-$root/traces/story/day1/states/out/state_58000.State}"
out="traces/teleport/$name"
frames=$(grep '^#;fin;' "$out/play/play.log" | tail -1 | cut -d';' -f3)
[ -n "$frames" ] || { echo "pilote sans fin : $out/play/play.log"; exit 1; }
goal=$(grep "^MI;" "$out/play/play.log" | tail -1 | cut -d";" -f9)
rm -rf "$out/seed" "$out/cfg4"; mkdir -p "$out/seed"
python -I tools/bizhawk-lua/mkconfig.py "$root/$out/cfg4" empty >/dev/null || exit 1
HADRON_OUT="$root/$out/seed/" HADRON_DAY=$day HADRON_MAP=$map HADRON_VARS=$vars HADRON_POKE=${HADRON_POKE:-} \
  HADRON_NEXT="$root/tools/bizhawk-lua/rand_seed.lua" HADRON_SEED_NEXT=npc_one_hp.lua \
  HADRON_ONE_HP=${HADRON_ONE_HP:-foe} HADRON_COMBO_GOAL=$goal HADRON_SCRIPT=screens.lua \
  HADRON_KEYS="$root/$out/play/play.keys" HADRON_FRAMES=$frames HADRON_EVERY=0 \
  python -I "$root/tools/bizhawk-lua/emuhawk.py" 1800 "--config=$root/$out/cfg4/config.ini" \
  "--load-state=$state" "--lua=$root/tools/bizhawk-lua/teleport.lua" "$root/rom/cra-usa.nds" >/dev/null 2>&1
echo "$name : $(grep -c '^S;' "$out/seed/rand_seed.log") graines ; après le combat : $(grep '^S;.*;02016E28$' "$out/seed/rand_seed.log" | tr '\n' ' ')"
