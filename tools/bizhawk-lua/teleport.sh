#!/bin/sh
# 12.4 (EXP-073, méthode « par commande », choix du développeur du 2026-12-06) : une scène relevée
# par téléportation, en deux passages de BizHawk depuis une photo faite avec une configuration de
# mkconfig.py (HADRON_STATE ; par défaut le matin du jour 2 de la partie propre,
# traces/story/day1/states/out/state_58000.State : explo-map.State, faite avec l'ancienne
# configuration, ne se charge pas), chacun avec sa configuration à part :
#   1. teleport.lua puis le pilote story_play.lua (les ordres) : il note les touches (play.keys) ;
#   2. teleport.lua, l'aide « adversaire à 1 PV » (npc_one_hp.lua, comme le pilote : un combat se
#      rejoue ainsi à l'identique), puis teleport_releve.lua avec ces touches : la photo de départ (director.bin,
#      mapctx.bin, game.bin, e600.bin), les commandes du script, le carnet de la carte, une
#      capture par image.
# Usage, depuis la racine du dépôt :
#   sh tools/bizhawk-lua/teleport.sh <nom> <jour> <carte> <ordres> [variables n=v,n=v]
#   HADRON_POKE="décalage=octet,…" (hexadécimal) : des octets du bloc de partie posés avec le jour
#   HADRON_ONE_HP : l'aide du combat aux deux passages (foe par défaut ; ours : une défaite ;
#   keep : nos PV gardés et aucune touche, la fin du temps)
# Sortie : traces/teleport/<nom>/play/ (le pilote) et traces/teleport/<nom>/releve/ (le relevé).
name=$1; day=$2; map=$3; orders=$4; vars=${5:-}
# La carte : son numéro dans la table (hadron maps) ; un nom ferait échouer teleport.lua avant
# son carnet, BizHawk figé sur la photo de départ.
case $map in ''|*[!0-9]*) echo "carte : un numéro (hadron maps), pas « $map »"; exit 1;; esac
root=$(pwd -W 2>/dev/null || pwd)
# HADRON_SAVERAM=copy (12.6, T) : la puce de sauvegarde du relevé copiée de celle de BizHawk (une
# partie valide : un écran qui enregistre puis relit la puce) ; sinon une puce vide.
saveram=empty; [ "${HADRON_SAVERAM:-}" = copy ] && saveram=""
state="${HADRON_STATE:-$root/traces/story/day1/states/out/state_58000.State}"
out="traces/teleport/$name"
rm -rf "$out"; mkdir -p "$out/play" "$out/releve"
python -I tools/bizhawk-lua/mkconfig.py "$root/$out/cfg1" $saveram >/dev/null || exit 1
HADRON_OUT="$root/$out/play/" HADRON_DAY=$day HADRON_MAP=$map HADRON_VARS=$vars HADRON_POKE=${HADRON_POKE:-} \
  HADRON_NEXT="$root/tools/bizhawk-lua/story_play.lua" HADRON_ORDERS="$root/$orders" HADRON_ONE_HP=${HADRON_ONE_HP:-foe} \
  python -I "$root/tools/bizhawk-lua/emuhawk.py" 1800 "--config=$root/$out/cfg1/config.ini" \
  "--load-state=$state" "--lua=$root/tools/bizhawk-lua/teleport.lua" "$root/rom/cra-usa.nds" >/dev/null 2>&1
frames=$(grep '^#;fin;' "$out/play/play.log" | tail -1 | cut -d';' -f3)
[ -n "$frames" ] || { echo "pilote sans fin : $out/play/play.log"; exit 1; }
# HADRON_PLAY_ONLY=1 (12.5, l'arcade ; demande du développeur du 2026-12-07) : le pilote seul ;
# le relevé se fait ensuite par teleport_fight.sh, sans ce second passage à une capture par image.
if [ "${HADRON_PLAY_ONLY:-}" = 1 ]; then echo "$name : $frames images (pilote seul)"; exit 0; fi
# Le combo demandé par la mission, lu par le pilote dans sa fiche (ligne MI de play.log ; vide : aucun).
goal=$(grep "^MI;" "$out/play/play.log" | tail -1 | cut -d";" -f9)
python -I tools/bizhawk-lua/mkconfig.py "$root/$out/cfg2" $saveram >/dev/null || exit 1
HADRON_OUT="$root/$out/releve/" HADRON_DAY=$day HADRON_MAP=$map HADRON_VARS=$vars HADRON_POKE=${HADRON_POKE:-} \
  HADRON_NEXT="$root/tools/bizhawk-lua/npc_one_hp.lua" HADRON_ONE_HP=${HADRON_ONE_HP:-foe} HADRON_COMBO_GOAL=$goal HADRON_SCRIPT=teleport_releve.lua \
  HADRON_KEYS="$root/$out/play/play.keys" \
  HADRON_FRAMES=$frames HADRON_EVERY=1 \
  python -I "$root/tools/bizhawk-lua/emuhawk.py" 1800 "--config=$root/$out/cfg2/config.ini" \
  "--load-state=$state" "--lua=$root/tools/bizhawk-lua/teleport.lua" "$root/rom/cra-usa.nds" >/dev/null 2>&1
echo "$name : $frames images ; $(grep -c '^SC' "$out/releve/story_film.log") commandes"
