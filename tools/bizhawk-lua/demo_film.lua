-- Phase 11, écran-titre, partie f-a (EXP-068) : un combat de démonstration de l'écran-titre,
-- noté tour par tour comme les combats contre l'IA (launch_film.lua : Robos, caméras, manette,
-- IA, pistolets, pods, bombes). ROM USA. Lancé par l'assistant avec une configuration de BizHawk à
-- part (--config) : la sauvegarde du développeur n'est jamais touchée.
--
-- Depuis titre-demo1.State ou titre-demo2.State (title_states.lua : « appuie », l'attente en
-- cours) : on ne touche à rien, le titre part vers la démo, qui rejoue ses touches enregistrées
-- (btl01, btl02). La « touche de départ » de launch_film.lua est le micro, qui n'est ni la
-- manette ni le stylet : ni l'attente du titre ni la démo ne la voient. La scène « attente »
-- (aucune touche) dure LAUNCH_FILM_FRAMES images après la sortie de notre Robo : un peu plus
-- que le combat (1 303 → 3 977 et 7 914 → 10 764 depuis l'allumage, relevé demo_look).
--
-- HADRON_DEMO=1 ou 2 → traces/demo_btl01.log ou traces/demo_btl02.log.
-- HADRON_SHOTS (f-d) : un dossier existant, terminé par « / », où photographier chaque image
-- (LAUNCH_FILM_SHOTS) ; le carnet va alors dans traces/demo_btl0n_shots.log, pour ne pas
-- remplacer celui de référence.

local demo = os.getenv("HADRON_DEMO") or "1"
LAUNCH_FILM_SHOTS = os.getenv("HADRON_SHOTS")
LAUNCH_FILM_AI = true
LAUNCH_FILM_GUN = true
LAUNCH_FILM_POD = true
LAUNCH_FILM_STATE = "C:/Emulators/BizHawk/NDS/State/titre-demo" .. demo .. ".State"
LAUNCH_FILM_START_KEY = "Microphone"
LAUNCH_FILM_SCENES = { "attente" }
LAUNCH_FILM_FRAMES = demo == "1" and 2700 or 2880
LAUNCH_FILM_OUT = "demo_btl0" .. demo .. (LAUNCH_FILM_SHOTS and "_shots" or "") .. ".log"
dofile("C:/hadron/tools/bizhawk-lua/launch_film.lua")
