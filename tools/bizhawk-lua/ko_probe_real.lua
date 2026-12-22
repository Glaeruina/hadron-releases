-- Phase 7, sous-étape 5, palier 1 (EXP-023, relevé 2) : ko_probe.lua en **vrai** combat.
--
-- Au garage, le KO n'existe pas (relevé 1 : `[combat + 0x24]` = 1, PV remis au plein par
-- `0x020E6994`). Ici, depuis `vrai-combat-deploye.State` (créé par launch_trace.lua, 60
-- images après la sortie du cube), notre Robo en 0x021C0614 (P1 à l'écran ; essai du
-- 2026-11-16 : 0x021C0214, pris dans le relevé 18 d'EXP-017, n'est pas un Robo dans cette
-- sauvegarde) ; l'adversaire (TF_01_H) en 0x021C40E0, d'après les lignes N de
-- launch_trace.log (qui a créé la sauvegarde) : il n'est pas vu à l'entrée d'UpdateRobo
-- (`0x020F5050`) dans les 10 premières images (deuxième essai : « Robos introuvables »).
--
-- Sortie : traces/ko_real.log, captures traces/ko_real_<image>.png
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --fullscreen --lua=...\ko_probe_real.lua ...\rom\cra-usa.nds

SCENE_OVERRIDE = "real"
STATE_OVERRIDE = "C:/Emulators/BizHawk/NDS/State/vrai-combat-deploye.State"
OUT_OVERRIDE = "C:/hadron/traces/ko_real.log"
KNOWN_S = 0x021C0614
KNOWN_S2 = 0x021C40E0
PLACE_NEAR = true
SKIP_WAIT = true
dofile("C:/hadron/tools/bizhawk-lua/ko_probe.lua")
