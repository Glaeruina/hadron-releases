#!/bin/sh
# 12.6, les films (EXP-073) : le carnet du lecteur de films d'une scène téléportée, rejouée depuis
# les touches du pilote avec la sonde des films en mode léger (movie_film.lua, HADRON_MOVIE_LIGHT :
# M, Q, T, t, C, S, B, F, sans le décodage), sans capture : un passage léger, à lancer après
# teleport.sh avec les mêmes jour, carte et variables. Les images s'alignent sur les captures du
# relevé de teleport.sh (même photo de départ, mêmes touches).
#
# Image : le même film, mais on note seulement quand le lecteur fait chaque tour et quels sons il
# demande.
#
# Usage, depuis la racine du dépôt :
#   sh tools/bizhawk-lua/teleport_movie.sh <nom> <jour> <carte> [variables du script, comme teleport.sh]
# Sortie : traces/teleport/<nom>/movie/movie.log (images comptées comme les captures du relevé).
# HADRON_MOVIE_SCRIPT=credits_film.lua (12.6, G) : le carnet du générique (credits.log) à la place.
# HADRON_MOVIE_SUB : un autre sous-dossier que movie/ (vidé au départ).
name=$1; day=$2; map=$3; vars=$4
# La carte : son numéro dans la table (hadron maps) ; un nom ferait échouer teleport.lua avant
# son carnet, BizHawk figé sur la photo de départ.
case $map in ''|*[!0-9]*) echo "carte : un numéro (hadron maps), pas « $map »"; exit 1;; esac
root=$(pwd -W 2>/dev/null || pwd)
# HADRON_SAVERAM=copy (12.6, T) : la puce de sauvegarde du relevé copiée de celle de BizHawk (une
# partie valide : un écran qui enregistre puis relit la puce) ; sinon une puce vide.
saveram=empty; [ "${HADRON_SAVERAM:-}" = copy ] && saveram=""
state="${HADRON_STATE:-$root/traces/story/day1/states/out/state_58000.State}"
film="traces/teleport/$name"
out="$film/${HADRON_MOVIE_SUB:-movie}"
frames=$(grep '^#;fin;' "$film/play/play.log" | tail -1 | cut -d';' -f3)
[ -n "$frames" ] || { echo "pilote sans fin : $film/play/play.log"; exit 1; }
rm -rf "$out" "$film/cfg3"; mkdir -p "$out"
# HADRON_PROBE="image,image" (credits_screens.lua, 12.6 G3) : les dossiers des états 2D, au nom
# de l'image de l'émulateur (le film part à l'image « F » de la téléportation).
free=$(grep '^F;' "$film/play/teleport.log" | cut -d';' -f2)
for n in $(echo "${HADRON_PROBE:-}" | tr ',' ' '); do mkdir -p "$out/${HADRON_SCENE:-credits}_$((free + n))"; done
python -I tools/bizhawk-lua/mkconfig.py "$root/$film/cfg3" $saveram >/dev/null || exit 1
t0=$(date +%s)
HADRON_OUT="$root/$out/" HADRON_DAY=$day HADRON_MAP=$map HADRON_VARS=$vars HADRON_POKE=${HADRON_POKE:-} \
  HADRON_NEXT="$root/tools/bizhawk-lua/npc_one_hp.lua" HADRON_ONE_HP=${HADRON_ONE_HP:-foe} \
  HADRON_SCRIPT=${HADRON_MOVIE_SCRIPT:-movie_film.lua} HADRON_MOVIE_LIGHT=1 HADRON_KEYS="$root/$film/play/play.keys" \
  HADRON_FRAMES=$frames HADRON_EVERY=0 \
  python -I "$root/tools/bizhawk-lua/emuhawk.py" 1800 "--config=$root/$film/cfg3/config.ini" \
  "--load-state=$state" "--lua=$root/tools/bizhawk-lua/teleport.lua" "$root/rom/cra-usa.nds" >/dev/null 2>&1
echo "$name : $frames images, $(( $(date +%s) - t0 )) s ; $(cat "$out"/*.log | grep -c '^[TE];') tours"
