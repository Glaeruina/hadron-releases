#!/bin/sh
# 12.4 (EXP-073, partie c4) : les combats d'un film de l'histoire, relevés en fenêtres parallèles.
#
# Image : le relevé allégé (story_releve.sh) ne note pas les combats. Ici, chaque fenêtre repart de
# la sauvegarde d'état d'avant un combat et joue la chaîne complète de 11.4 (npc_one_hp.lua →
# block_dump.lua → npc_film.lua → garage_film.lua, avec la carte) : la demande du match (U), le
# carnet du combat (M, K, Q, J), l'écran d'avant-combat (RQ, RT), les photos de la partie
# (blocks.log), plus l'empreinte de chaque image (HadronFrames). Même règle de coupe que
# story_releve.sh : la fenêtre reprise de state_<s> commence à l'image s + 2, et aucune touche
# n'est tenue à l'image s + 1.
#
# Usage, depuis la racine du dépôt :
#   sh tools/bizhawk-lua/story_fights.sh <film.keys> <dossier des états> <sortie> <s:fin,s:fin,…>
# STORY_ONE_HP=none : sans l'aide à 1 PV (le combat joué jusqu'au bout ; la suite du film
# diverge).
# Sortie : <sortie>/w<s>/out/ pour chaque fenêtre (garage.log, npc_film.log, blocks.log,
# map_film.log, frames.log…), <sortie>/w<s>/run.txt (les images, la durée).
keys=$1; states=$2; out=$3; windows=$4
root=$(pwd -W 2>/dev/null || pwd)
for wnd in $(echo "$windows" | tr ',' ' '); do
  s=${wnd%%:*}; e=${wnd##*:}
  first=$((s + 2))
  dir="$out/w$s"
  rm -rf "$dir"
  python -I tools/bizhawk-lua/mkconfig.py "$dir" empty >/dev/null || exit 1
  mkdir -p "$dir/out"
  (
    t0=$(date +%s)
    HADRON_OUT="$root/$dir/out/" HADRON_KEYS="$root/$keys" HADRON_FIRST=$first \
      HADRON_FRAMES=$((e - first + 1)) HADRON_BASE=1 HADRON_EVERY=0 HADRON_MAP=1 \
      HADRON_FRAMES_LOG="$root/$dir/out/frames.log" HADRON_ONE_HP=${STORY_ONE_HP:-foe} \
      HADRON_SCRIPT=block_dump.lua HADRON_NEXT=npc_film.lua \
      python -I "$root/tools/bizhawk-lua/emuhawk.py" 3600 "--config=$root/$dir/config.ini" \
      "--load-state=$root/$states/state_$(printf %05d "$s").State" \
      --open-ext-tool-dll=HadronFrames.dll \
      "--lua=$root/tools/bizhawk-lua/npc_one_hp.lua" "$root/rom/cra-usa.nds" >/dev/null 2>&1
    echo "fenêtre $s : images $first à $e, $(( $(date +%s) - t0 )) s" > "$dir/run.txt"
  ) &
done
wait
cat "$out"/w*/run.txt
