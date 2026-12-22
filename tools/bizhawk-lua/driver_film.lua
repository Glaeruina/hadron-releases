-- Phase 9, sous-étape 6 (audio), EXP-057, palier 3, pas 3c et 3f2 : le relevé du séquenceur.
-- ROM USA. Lancé par l'assistant.
--
-- Image : le vrai combat d'une arène (launch_film.lua, vrai-combat-depart.State), avec trois
-- micros : celui du chef d'orchestre (sound_hooks.lua : ce que le jeu demande), la caméra sur
-- son bureau (nns_hooks.lua, pas 3f2 : les lecteurs de NitroSystem, les commandes et l'instant
-- de leur envoi) et la caméra au-dessus du musicien (driver_hooks.lua : la mémoire du pilote à
-- chaque tour, ce qu'il écrit dans les registres).
--
-- Scène « attente » : le lancement (SEQ_BATTLESTART, puis la musique de l'arène au tir du
-- canon), puis, notre Robo sorti, plus aucune touche pendant 1 500 images (≈ 25 s de
-- musique) ; l'adversaire (TF_01) se bat : ses tirs, ses coups et les nôtres reçus font les
-- bruitages.
--
-- Arène : DRIVER_ARENAS[1] (posé par parallel.py ; stage001 par défaut, SEQ_BASIC ; stage016 :
-- SEQ_BADMEN). Sortie : traces/launch_film_<arène><DRIVER_SUFFIX>.log (lignes du film, s… du
-- son, n… de NitroSystem, a… du pilote) ; avec stage001, traces/audio/arm7_bios<…>.bin (la
-- zone « ARM7 BIOS » de BizHawk : le freebios, H-065). DRIVER_SUFFIX : « _pilote2 » (pas 3f2 ;
-- le relevé du pas 3c, sans les lignes n… ni aP, est « _pilote »).
--
-- Avec le son (palier 4, une arène, DRIVER_WAV = true posé par un script d'instance) :
--   EmuHawk.exe --dump-type=wave --dump-name=S:/…/traces/audio/<arène>_pilote3.wav
--     --dump-length=2500 --dump-close --lua=<script d'instance> rom/cra-usa.nds
--
-- Lancement (par l'assistant, après python -I tools/bizhawk-lua/check.py) :
--   python -I tools/bizhawk-lua/parallel.py tools/bizhawk-lua/driver_film.lua 2 stage001 stage016
--     --var DRIVER_ARENAS --prefix pilote

local arena = (DRIVER_ARENAS or { "stage001" })[1]
local suffix = DRIVER_SUFFIX or "_pilote2"
-- DRIVER_TOOL (palier 4) : les guets du son sont posés par l'outil C# HadronSound
-- (tools/bizhawk-sound, mêmes lignes, dans son propre journal) ; Lua ne fait que le film.
LAUNCH_FILM_SOUND = not DRIVER_TOOL
LAUNCH_FILM_DRIVER = not DRIVER_TOOL
LAUNCH_FILM_NNS = not DRIVER_TOOL
if arena == "stage001" and not DRIVER_TOOL then
  LAUNCH_FILM_BIOS = "C:/hadron/traces/audio/arm7_bios" .. suffix .. ".bin"
end
LAUNCH_FILM_ARENAS = { arena }
LAUNCH_FILM_SCENES = { "attente" }
LAUNCH_FILM_FRAMES = 1500
LAUNCH_FILM_SUFFIX = suffix
-- DRIVER_WAV (palier 4) : EmuHawk enregistre le son (--dump-type=wave …) ; il s'arrête seul.
LAUNCH_FILM_NO_EXIT = DRIVER_WAV
dofile("C:/hadron/tools/bizhawk-lua/launch_film.lua")
