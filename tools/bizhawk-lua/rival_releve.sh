#!/bin/sh
# AJ3 (l'après-jeu, les rivaux de eve_bossbattle) : les deux relevés téléportés d'un rival au
# jour 21, sans relevé lourd du combat (choix du développeur, 2026-12-09 : la routine du combat
# est jugée sur Dennis, boss_gun) :
#   rival_<nom>_no   la partie telle quelle : le refus ;
#   rival_<nom>_yes  la condition posée au plus juste (le poke du générateur
#                    teleport_scenes::a_rival_poke, ou HADRON_VARS / un poke donné) : la question,
#                    le combat (adversaire à 1 PV), le retour, la récompense.
# Le scénario (tools/bizhawk-lua/teleport/rival_<nom>.orders) : posé dans la carte, parler au
# rival ; avec une zone (X Y, les pieds du héros), s'y placer seulement. HADRON_RIVAL_FROM="<carte>
# <passage>" : posé dans une carte voisine, le héros entre à pied (les cellules animées de la
# carte, que la photo de départ ne garde pas, partent alors de leur première page : neo_2f).
#
# Usage, depuis la racine du dépôt :
#   sh tools/bizhawk-lua/rival_releve.sh <nom> <carte n°> <condition hexa | -> <PERSONNAGE> [X Y]
#   HADRON_RIVAL_POKE : un poke imposé (la condition « - ») ; HADRON_RIVAL_VARS : des variables
#   posées pour l'acceptation seulement ; HADRON_RIVAL_ONLY=yes|no : un seul des deux relevés.
name=$1; map=$2; cond=$3; who=$4; x=${5:-}; y=${6:-}
from=${HADRON_RIVAL_FROM:-}; post=$map; [ -n "$from" ] && post=${from%% *}
orders="tools/bizhawk-lua/teleport/rival_$name.orders"
{
  echo "# AJ3 : le rival $who (carte $map, condition $cond), écrit par rival_releve.sh."
  echo "actors"
  echo "free 300"
  # HADRON_RIVAL_PRE="ordre;ordre" : des ordres joués avant la sortie (TAMA_B : posé dans
  # neo_labo_B, « exit 0 1500;free 600 » mène à neo_passage, d'où le labo A est entré).
  echo "${HADRON_RIVAL_PRE:-}" | tr ';' '
' | while read -r o; do [ -n "$o" ] && echo "$o"; done
  # HADRON_RIVAL_ARRIVE : l'ordre joué pendant le chargement de la carte entrée à pied (« keys
  # 150 - » : aucune touche ; un A du pilote au milieu d'un chargement est lu par le jeu à un
  # moment qui varie, que le juge ne sait pas rejouer : rival_sugar_yes, AJ5).
  if [ -n "$from" ]; then echo "exit ${from#* } 1500"; echo "${HADRON_RIVAL_ARRIVE:-free 600}"; echo "actors"; fi
  # Avec une zone, pas de réplique d'abord : parler au rival lancerait aussi son combat libre du
  # jour 21 (eve_freebattle09, IBUKI) ; la zone fait elle-même la présentation la première fois.
  # HADRON_RIVAL_VIA="X Y;X Y" : des points de passage, pour ne pas toucher en chemin un autre
  # pupitre (les combats libres du dojo et de sta_hall).
  echo "${HADRON_RIVAL_VIA:-}" | tr ';' '
' | while read -r v; do [ -n "$v" ] && echo "walk $v 900"; done
  if [ -n "$x" ]; then echo "walk $x $y 900"; else echo "talk $who"; fi
  # HADRON_RIVAL_POST="ordre;ordre" : des ordres joués à l'arrivée (une zone de mode 1, comme le
  # lit de Pete : regarder vers le haut et appuyer sur A, « keys 20 Up;keys 4 -;keys 2 A »).
  echo "${HADRON_RIVAL_POST:-}" | tr ';' '
' | while read -r o; do [ -n "$o" ] && echo "$o"; done
  echo "free 9000"
  echo "actors"
  echo "keys 120 -"
} > "$orders"
poke=${HADRON_RIVAL_POKE:-}
if [ "$cond" != "-" ]; then
  poke=$(HADRON_COND=$cond cargo test -q -p hadron-assets --test tests teleport_scenes::a_rival_poke \
    -- --ignored --nocapture 2>/dev/null | sed -n 's/^POKE=//p')
  [ -n "$poke" ] || { echo "$name : condition $cond sans poke"; exit 1; }
fi
only=${HADRON_RIVAL_ONLY:-}
[ "$only" = yes ] || sh tools/bizhawk-lua/teleport.sh "rival_${name}_no" 21 "$post" "$orders"
[ "$only" = no ] || HADRON_POKE="$poke" sh tools/bizhawk-lua/teleport.sh "rival_${name}_yes" 21 "$post" "$orders" "${HADRON_RIVAL_VARS:-}"
