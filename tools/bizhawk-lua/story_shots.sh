#!/bin/sh
# 12.4 (EXP-073) : de vraies captures de quelques images d'un long film, refaites depuis la
# sauvegarde d'état la plus proche (le relevé ne garde que leurs empreintes : HadronFrames).
#
# Usage, depuis la racine du dépôt :
#   sh tools/bizhawk-lua/story_shots.sh <film.keys> <dossier des états> <sortie> <images…>
# Les états sont state_<image>.State, rangés à la fin de cette image (un tous les 1 000 :
# screens.lua HADRON_STATES ou story_play.lua HADRON_STATE_EVERY). Une image n est refaite depuis
# le plus grand état s tel que s + 2 ≤ n (BizHawk joue une image sans touches au chargement :
# story_releve.sh). Captures : <sortie>/<image>.png (00000 à 5 chiffres, comme screens.lua).
# STORY_SCRIPT : un autre script que screens.lua, qui finit par lui (une sonde : door_probe.lua).
keys=$1; states=$2; out=$3; shift 3
root=$(pwd -W 2>/dev/null || pwd)
mkdir -p "$out"
python -I tools/bizhawk-lua/mkconfig.py "$out/cfg" empty >/dev/null || exit 1
for n in "$@"; do
  s=$(( (n - 2) / 1000 * 1000 ))
  state=""
  first=1
  if [ "$s" -gt 0 ]; then
    state="--load-state=$root/$states/state_$(printf %05d "$s").State"
    first=$((s + 2))
  fi
  HADRON_OUT="$root/$out/" HADRON_KEYS="$root/$keys" HADRON_FIRST=$first \
    HADRON_FRAMES=$((n - first + 1)) HADRON_SHOTS=$n HADRON_ONE_HP=foe HADRON_SCRIPT=${STORY_SCRIPT:-screens.lua} \
    python -I "$root/tools/bizhawk-lua/emuhawk.py" 600 "--config=$root/$out/cfg/config.ini" $state \
    "--lua=$root/tools/bizhawk-lua/npc_one_hp.lua" "$root/rom/cra-usa.nds" >/dev/null 2>&1
  ls "$out/$(printf %05d "$n").png"
done
