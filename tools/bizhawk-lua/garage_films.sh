#!/bin/sh
# M6-c0, lot d (EXP-074) : des films du Garage avec la carte, une capture par image, depuis
# explo-map.State et une copie de la sauvegarde du développeur.
#   polish_left   l'établi en main gauche (System, Lefty), garage_polish_left.keys (les gestes de
#                 garage_polish.keys en miroir, écrits par garage_polish_left.py) ;
#   pose_left     les poses, les mêmes touches en main gauche (garage_diorama_pose.keys) ;
#   drawers       la fiche entière d'un tiroir, puis le Garage rouvert (garage_drawers.keys), tous
#                 les dioramas possédés ;
#   limits_a, limits_b   (lot f) les membres poussés contre le corps (garage_limits_*.keys ; b sans
#                 captures) ;
#   special       (lot f) la pose spéciale de LT_01, toutes les pièces débloquées (garage_special.keys) ;
#   special_jm    (lot f) celle de SP_03, possédé (HADRON_OWN, son rang ; garage_special_jm.keys).
#
# Usage, depuis la racine du dépôt : sh tools/bizhawk-lua/garage_films.sh <film>…
# Sortie : traces/menus/garage/<dossier>/ (polish_left, diorama_pose_left, drawers).
root=$(pwd -W 2>/dev/null || pwd)
film() { # touches, dossier de sortie, images, main gauche, dioramas, pièces, corps de plus, une capture toutes les
  out="traces/menus/garage/$2"
  rm -rf "$out"; mkdir -p "$out"
  python -I tools/bizhawk-lua/mkconfig.py "$root/$out/cfg" realtime >/dev/null || return 1
  HADRON_OUT="$root/$out/" HADRON_FRAMES=$3 HADRON_EVERY=${8:-1} HADRON_LEFTY=$4 HADRON_DIORAMAS=$5 \
    HADRON_UNLOCK=${6:-0} HADRON_OWN=$7 HADRON_MAP=1 HADRON_NO_PROBE=1 HADRON_KEYS="$root/tools/bizhawk-lua/$1.keys" \
    python -I tools/bizhawk-lua/emuhawk.py 3600 "--config=$root/$out/cfg/config.ini" \
    "--load-state=C:/Emulators/BizHawk/NDS/State/explo-map.State" \
    "--lua=$root/tools/bizhawk-lua/garage_film.lua" "$root/rom/cra-usa.nds" >/dev/null 2>&1
  echo "$2 : $(ls "$out" | grep -c png) captures"
}
for name in "$@"; do
  case $name in
    polish_left) film garage_polish_left polish_left 10030 1 0 &;;
    pose_left) film garage_diorama_pose diorama_pose_left 6700 1 0 &;;
    drawers) film garage_drawers drawers 10400 0 1 &;;
    limits_a) film garage_limits_a limits_a 16100 0 0 &;;
    limits_b) film garage_limits_b limits_b 22800 0 0 0 "" 1000 &;;
    special) film garage_special special 12100 0 0 1 &;;
    special_jm) film garage_special_jm special_jm 6900 0 0 0 48 &;;
    *) echo "film inconnu : $name"; exit 1;;
  esac
done
wait
