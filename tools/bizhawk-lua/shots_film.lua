-- Phase 9, sous-étape 1, palier 0 : les captures de référence du banc de comparaison d'images.
-- ROM USA.
--
-- Image : on rejoue un film du balayage (EXP-037) et on photographie l'écran de la DS à
-- chaque image ; Hadron rejoue le même film, se photographie, et compare pixel par pixel.
--
-- Film : celui de pickup_film.lua en mode balayage (SWEEP_ONLY, une scène par fiche), écrit
-- dans traces/shots/ au lieu de traces/sweep/ (SWEEP_OUT), et les captures
-- traces/shots/<famille>_<fiche>_<image>.png (SHOTS). Défaut : les jambes Standard (leg001 :
-- marche, sauts, airdash ; seulement les Robos et l'arène, rien de dessiné provisoirement).
-- Le dossier traces/shots/ doit exister (Lua ne sait pas le créer), avec la liste des fiches :
--   cargo run -p hadron-cli -- sheets rom/cra-usa.nds body gun bomb pod leg > traces/shots/sheets.txt
-- Comparaison :
--   cargo run -p hadron-client -- --film traces/shots/leg_leg001.log --legs leg001
--     --shots out/shots/leg_leg001 --against traces/shots/leg_leg001
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --fullscreen --lua=...\shots_film.lua ...\rom\cra-usa.nds

SWEEP_ONLY = SWEEP_ONLY or { "leg;leg001" }
SWEEP_LIST = "C:/hadron/traces/shots/sheets.txt"
SWEEP_OUT = "shots/"
SHOTS = true
dofile("C:/hadron/tools/bizhawk-lua/sweep_film.lua")
