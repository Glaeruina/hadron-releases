#!/bin/sh
# 12.4, la boutique, partie a : les deux films du développeur (traces/shop/<film>.bk2) rejoués par
# BizHawk (--movie), chacun dans son BizHawk (configuration et sauvegarde à soi : mkconfig.py), avec
# shop_releve.lua (état de départ, commandes du script, carnet de la carte, une capture par image)
# et le micro du son (HadronSound). Sortie : traces/shop/<film>/.
# HADRON_TOOL=coverage : la carte de couverture (HadronCoverage) au lieu du micro du son, sans
# captures → traces/coverage/<film>.log.
# HADRON_TOOL=brush : le carnet du concours de nettoyage (brush_film.lua) → <dossier>/<film>-brush/shots/.
# HADRON_TOOL=probe : les états 2D (probe2d.lua) aux images de PROBES_<film> (tirets en soulignés),
# sans captures ni son → traces/shop/<film>-probe/shots/map_<image + 1>/.
# Images : la longueur du film moins 1 (la ligne 0 est jouée avant le script : bk2_keys.py).
root=$(pwd -W 2>/dev/null || pwd)
# Le dossier des films (traces/shop par défaut ; traces/brush pour le concours de nettoyage, 12.5).
base=${HADRON_FILMS_DIR:-traces/shop}
for film in ${FILMS:-boutique-pieces:5242 boutique-dioramas:3837}; do
  name=${film%%:*}; frames=${film##*:}
  out="$base/$name"
  [ "${HADRON_TOOL:-}" = coverage ] && out="$base/$name-coverage"
  [ "${HADRON_TOOL:-}" = probe ] && out="$base/$name-probe"
  [ "${HADRON_TOOL:-}" = brush ] && out="$base/$name-brush"
  # Le don de chiffons (HADRON_CLOTHS=1, brush_film.lua) : un dossier à part.
  [ "${HADRON_TOOL:-}" = brush ] && [ "${HADRON_CLOTHS:-}" = 1 ] && out="$base/$name-brush-cloths"
  # Les relevés de la puce 3D (HADRON_GPU, brush_film.lua) : un dossier à part, et son vram/.
  [ "${HADRON_TOOL:-}" = brush ] && [ -n "${HADRON_GPU:-}" ] && out="$base/$name-brush-gpu"
  rm -rf "$out"; mkdir -p "$out/shots"
  [ -n "${HADRON_GPU:-}" ] && mkdir -p "$out/shots/vram"
  probes=""
  if [ "${HADRON_TOOL:-}" = probe ]; then
    probes=$(eval echo "\${PROBES_$(echo "$name" | tr '-' '_'):-}")
    for p in $(echo "$probes" | tr ',' ' '); do mkdir -p "$out/shots/map_$((p + 1))"; done
  fi
  python -I tools/bizhawk-lua/mkconfig.py "$out/cfg" empty >/dev/null || exit 1
  cp rom/cra-usa.sav "$out/cfg/saveram/Custom Robo Arena (USA).SaveRAM"
  (
    if [ "${HADRON_TOOL:-}" = coverage ]; then
      mkdir -p traces/coverage
      HADRON_OUT="$root/$out/shots/" HADRON_FRAMES=$frames HADRON_COVERAGE="$root/traces/coverage/$name" \
        python -I "$root/tools/bizhawk-lua/emuhawk.py" 1800 "--config=$root/$out/cfg/config.ini" \
        "--movie=$root/$base/$name.bk2" --open-ext-tool-dll=HadronCoverage.dll \
        "--lua=$root/tools/bizhawk-lua/screens.lua" "$root/rom/cra-usa.nds" >/dev/null 2>&1
    elif [ "${HADRON_TOOL:-}" = brush ]; then
      # 12.5, partie B : le carnet du concours de nettoyage (brush_film.lua), sans captures ni son.
      HADRON_OUT="$root/$out/shots/" HADRON_FRAMES=$frames HADRON_EVERY=0 HADRON_BRUSH=1         python -I "$root/tools/bizhawk-lua/emuhawk.py" 1800 "--config=$root/$out/cfg/config.ini"         "--movie=$root/$base/$name.bk2" "--lua=$root/tools/bizhawk-lua/shop_releve.lua"         "$root/rom/cra-usa.nds" >/dev/null 2>&1
    elif [ "${HADRON_TOOL:-}" = probe ]; then
      HADRON_OUT="$root/$out/shots/" HADRON_FRAMES=$frames HADRON_EVERY=0 HADRON_PROBE="$probes"         python -I "$root/tools/bizhawk-lua/emuhawk.py" 1800 "--config=$root/$out/cfg/config.ini"         "--movie=$root/$base/$name.bk2" "--lua=$root/tools/bizhawk-lua/shop_releve.lua"         "$root/rom/cra-usa.nds" >/dev/null 2>&1
    else
      HADRON_OUT="$root/$out/shots/" HADRON_FRAMES=$frames HADRON_EVERY=1 \
        HADRON_SOUND="$root/$out/shots/sound.log" HADRON_SOUND_SCENE=$name \
        python -I "$root/tools/bizhawk-lua/emuhawk.py" 1800 "--config=$root/$out/cfg/config.ini" \
        "--movie=$root/$base/$name.bk2" --open-ext-tool-dll=HadronSound.dll \
        "--lua=$root/tools/bizhawk-lua/shop_releve.lua" "$root/rom/cra-usa.nds" >/dev/null 2>&1
    fi
    echo "$name fini"
  ) &
done
wait
