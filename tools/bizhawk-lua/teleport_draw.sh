#!/bin/sh
# M6-c0, étape 3 (les restes des juges) : le relevé de teleport_fight.sh, rejoué depuis les mêmes
# touches du pilote (traces/teleport/<nom>/play/play.keys), avec en plus, à la fin des images
# demandées, la liste de polygones que la puce 3D va dessiner (npc_launch_draw.lua, gpu3d_read.py :
# les coins après découpage, la mémoire vidéo).
#
# Usage, depuis la racine du dépôt :
#   HADRON_DRAW_AT=2405,5841 sh tools/bizhawk-lua/teleport_draw.sh <nom> <jour> <carte> [variables]
#   HADRON_ONE_HP : l'aide du combat (foe par défaut, comme teleport_fight.sh).
# Sortie : traces/teleport/<nom>/draw/ (npc_launch_draw.log, vram/, une capture de chaque image
# demandée, pour vérifier qu'elle est celle du relevé de référence).
# Léger (2026-12-12) : les touches seules (screens.lua), sans les carnets ni une capture par image
# (7 images par seconde avec eux), et le film arrêté juste après la dernière image demandée
# (HADRON_DRAW_TO : plus loin, pour ranger des sauvegardes jusque-là).
# Sauvegardes d'état (2026-12-12, demande du développeur) : chaque passage en range une environ
# toutes les 2 000 images dans traces/teleport/<nom>/states/ (screens.lua, HADRON_STATE_EVERY) ;
# le passage suivant repart de la dernière qui précède la première image demandée, sans refaire
# la téléportation ni le début du film.
name=$1; day=$2; map=$3; vars=${4:-}
root=$(pwd -W 2>/dev/null || pwd)
out="traces/teleport/$name"
[ -n "$(grep '^#;fin;' "$out/play/play.log")" ] || { echo "pilote sans fin : $out/play/play.log"; exit 1; }
first_at=$(echo "${HADRON_DRAW_AT:?}" | tr ',' '\n' | sort -n | head -1)
last=$(echo "$HADRON_DRAW_AT" | tr ',' '\n' | sort -n | tail -1)
to=${HADRON_DRAW_TO:-$((last + 5))}
goal=$(grep "^MI;" "$out/play/play.log" | tail -1 | cut -d";" -f9)
rm -rf "$out/draw" "$out/cfgdraw"; mkdir -p "$out/draw/vram" "$out/states" traces/bizhawk/gpu3d_npc
python -I tools/bizhawk-lua/mkconfig.py "$root/$out/cfgdraw" empty >/dev/null || exit 1
# HADRON_DRAW_SCRIPT=teleport_releve.lua avec HADRON_PROBE=<images> : l'état 2D du jeu à ces images
# (probe2d.lua, ≈ 80 guets d'écriture pendant tout le film ; les registres qui ne se relisent pas,
# MOSAIC ou les défilements, sont « inconnus » s'ils ont été écrits avant une reprise) ->
# draw/map_<image de l'émulateur>/ : HADRON_PROBE_BASE, l'image de l'émulateur au départ du film
# (la ligne « #;relevé » de probe2d.log moins l'image du film moins 1 ; 58 103 depuis
# l'état du jour 1, sans reprise).
for p in $(echo "${HADRON_PROBE:-}" | tr ',' ' '); do mkdir -p "$out/draw/map_$((${HADRON_PROBE_BASE:-0} + p + 1))"; done
# La reprise : la dernière sauvegarde « image;combats » dont l'image + 2 vient avant la première
# image demandée (l'image + 1 est jouée sans touches au chargement).
resume=$(awk -F';' -v at="$first_at" '$1 + 2 <= at { if ($1 + 0 > best) { best = $1 + 0; line = $0 } } END { print line }' "$out/states/states.log" 2>/dev/null)
if [ -n "$resume" ]; then
  s=${resume%%;*}; done_=${resume##*;}
  first=$((s + 2))
  state="$root/$out/states/state_$(printf %05d "$s").State"
  lua="$root/tools/bizhawk-lua/npc_launch_draw.lua"
else
  s=0; done_=0; first=1
  state="${HADRON_STATE:-$root/traces/story/day1/states/out/state_58000.State}"
  lua="$root/tools/bizhawk-lua/teleport.lua"
fi
t0=$(date +%s)
HADRON_OUT="$root/$out/draw/" HADRON_DAY=$day HADRON_MAP=$map HADRON_VARS=$vars HADRON_POKE=${HADRON_POKE:-} \
  HADRON_NEXT="$root/tools/bizhawk-lua/npc_launch_draw.lua" HADRON_DRAW_NEXT=${HADRON_DRAW_NEXT:-npc_one_hp.lua} HADRON_DRAW_AT=$HADRON_DRAW_AT \
  HADRON_GPU3D_MATCH=cfgdraw \
  HADRON_ONE_HP=${HADRON_ONE_HP:-foe} HADRON_ONE_HP_DONE=$done_ HADRON_COMBO_GOAL=$goal \
  HADRON_SCRIPT=${HADRON_DRAW_SCRIPT:-screens.lua} HADRON_SHOTS=$HADRON_DRAW_AT \
  HADRON_STATE_EVERY=2000 HADRON_STATE_DIR="$root/$out/states/" \
  HADRON_KEYS="$root/$out/play/play.keys" HADRON_FIRST=$first HADRON_FRAMES=$((to - first + 1)) \
  python -I "$root/tools/bizhawk-lua/emuhawk.py" 3600 "--config=$root/$out/cfgdraw/config.ini" \
  "--load-state=$state" "--lua=$lua" "$root/rom/cra-usa.nds" >/dev/null 2>&1
echo "$name : images $first à $to (repris de $s), $(( $(date +%s) - t0 )) s ; $(grep -c '^#;relevé' "$out/draw/npc_launch_draw.log" 2>/dev/null) listes"
