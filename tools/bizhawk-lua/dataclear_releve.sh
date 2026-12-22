#!/bin/sh
# Écran d'effacement des données, partie a : les deux films (dataclear_no, dataclear_yes) depuis
# l'allumage avec la partie de rom/cra-usa.sav, chacun dans son BizHawk (configuration et sauvegarde à
# soi : mkconfig.py), une capture
# par image (screens.lua) et le micro du son (HadronSound). Sortie : traces/dataclear/<film>/
# (HADRON_RELEVE_DIR pour un autre dossier : les autres films depuis l'allumage, reload_quit…).
root=$(pwd -W 2>/dev/null || pwd)
for film in ${FILMS:-dataclear_no:2600 dataclear_yes:3500}; do
  name=${film%%:*}; frames=${film##*:}
  out="${HADRON_RELEVE_DIR:-traces/dataclear}/$name"
  rm -rf "$out"; mkdir -p "$out/shots"
  python -I tools/bizhawk-lua/mkconfig.py "$out/cfg" empty >/dev/null || exit 1
  # La partie : une copie de rom/cra-usa.sav (le titre n'ouvre l'effacement qu'avec une partie).
  # HADRON_RELEVE_SAVE : une autre puce de départ (l'après-jeu : traces/afterplay/after21.sav).
  cp "${HADRON_RELEVE_SAVE:-rom/cra-usa.sav}" "$out/cfg/saveram/Custom Robo Arena (USA).SaveRAM"
  (
    HADRON_OUT="$root/$out/shots/" HADRON_KEYS="$root/tools/bizhawk-lua/$name.keys" \
      HADRON_FRAMES=$frames HADRON_EVERY=1 HADRON_SOUND="$root/$out/sound.log" HADRON_SOUND_SCENE=$name \
      python -I "$root/tools/bizhawk-lua/emuhawk.py" 1800 "--config=$root/$out/cfg/config.ini" \
      --open-ext-tool-dll=HadronSound.dll "--lua=$root/tools/bizhawk-lua/screens.lua" \
      "$root/rom/cra-usa.nds" >/dev/null 2>&1
    echo "$name fini"
  ) &
done
wait
