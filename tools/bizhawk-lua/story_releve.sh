#!/bin/sh
# 12.4 (EXP-073) : le relevé d'un long film de l'histoire, en morceaux joués en parallèle.
#
# Image : on coupe le film en morceaux ; chacun repart d'une sauvegarde d'état du passage rapide
# (screens.lua, HADRON_STATES, ou story_play.lua, HADRON_STATE_EVERY) et tourne dans son propre
# BizHawk (configuration à part). Chaque morceau joue le relevé allégé (story_film.lua : les
# commandes de script, le carnet de la carte, l'aide à 1 PV) et note l'empreinte de chaque image
# (outil HadronFrames, tools/bizhawk-frames) au lieu d'une capture PNG. Les carnets gardent les
# numéros du film entier (HADRON_FIRST, HADRON_BASE) ; story_merge.py met les morceaux bout à bout.
# Mesuré le 2026-12-04 sur 4 000 images : 300 s avec npc_film.lua et une capture par image, 67 s
# ainsi (le jeu seul : 43 s).
#
# Usage, depuis la racine du dépôt (HadronFrames compilé : dotnet build tools/bizhawk-frames -c Release) :
#   sh tools/bizhawk-lua/story_releve.sh <film.keys> <images> <dossier des états> <sortie> <coupes> [états 2D]
#     <coupes>   les images où couper, séparées par des virgules : chacune a son state_<image>.State
#                (rangé à la fin de cette image), aucune touche n'est tenue à l'image suivante, et
#                elle tombe hors des combats (l'aide à 1 PV s'arme à MatchStart)
#     [états 2D] les images des états 2D (HADRON_PROBE ; coûteux : ≈ 80 guets d'écriture), séparées
#                par des virgules ; à réserver aux passages qu'une partie étudie
# Sortie : <sortie>/c<k>/out/ pour chaque morceau (frames.log, story_film.log, map_film.log…),
# <sortie>/c<k>/run.txt (les images, la durée).
# HADRON_SAVE=<fichier> : la partie de départ (copie), au lieu d'une puce vierge.
# HADRON_TOOL=sound : le micro du son (outil HadronSound, <sortie>/c<k>/out/sound.log) au lieu des
# empreintes.
dll=HadronFrames.dll
[ "${HADRON_TOOL:-}" = sound ] && dll=HadronSound.dll
keys=$1; total=$2; states=$3; out=$4; cuts=$5; probes=${6:-}
root=$(pwd -W 2>/dev/null || pwd)
# BizHawk joue une image, sans touches, entre le chargement d'un état donné en ligne de commande et
# le départ du script (EXP-073 : l'état de la fin de l'image 7 000 repart avec le compteur à
# 7 002). Un morceau repris de state_<c> commence donc à l'image c + 2 ; l'image c + 1 est relevée
# par le morceau d'avant, et une coupe doit tomber où aucune touche n'est tenue à l'image c + 1.
starts="0 $(echo "$cuts" | tr ',' ' ')"
ends="$(for c in $(echo "$cuts" | tr ',' ' '); do printf '%s ' $((c + 1)); done)$total"
set -- $ends
k=0
for s in $starts; do
  e=$1; shift
  first=1
  [ "$s" -gt 0 ] && first=$((s + 2))
  dir="$out/c$k"
  rm -rf "$dir"
  python -I tools/bizhawk-lua/mkconfig.py "$dir" empty >/dev/null || exit 1
  # HADRON_SAVE : une sauvegarde copiée dans le dossier SaveRAM du morceau (sinon puce vierge).
  [ -n "${HADRON_SAVE:-}" ] && cp "$HADRON_SAVE" "$dir/saveram/Custom Robo Arena (USA).SaveRAM"
  mkdir -p "$dir/out"
  # Les dossiers des états 2D de ce morceau (map_<image de l'émulateur> = 1 + image du film).
  for p in $(echo "$probes" | tr ',' ' '); do
    if [ "$p" -ge "$first" ] && [ "$p" -le "$e" ]; then mkdir -p "$dir/out/map_$((p + 1))"; fi
  done
  state=""
  [ "$s" -gt 0 ] && state="--load-state=$root/$states/state_$(printf %05d "$s").State"
  (
    t0=$(date +%s)
    HADRON_OUT="$root/$dir/out/" HADRON_KEYS="$root/$keys" HADRON_FIRST=$first \
      HADRON_FRAMES=$((e - first + 1)) HADRON_BASE=1 HADRON_EVERY=0 HADRON_PROBE="$probes" \
      HADRON_FRAMES_LOG="$root/$dir/out/frames.log"       HADRON_SOUND="$root/$dir/out/sound.log" HADRON_SOUND_SCENE=histoire HADRON_ONE_HP=foe HADRON_SCRIPT=story_film.lua \
      python -I "$root/tools/bizhawk-lua/emuhawk.py" 3600 "--config=$root/$dir/config.ini" $state \
      --open-ext-tool-dll=$dll \
      "--lua=$root/tools/bizhawk-lua/npc_one_hp.lua" "$root/rom/cra-usa.nds" >/dev/null 2>&1
    echo "morceau $k : images $first à $e, $(( $(date +%s) - t0 )) s" > "$dir/run.txt"
  ) &
  k=$((k + 1))
done
wait
cat "$out"/c*/run.txt
