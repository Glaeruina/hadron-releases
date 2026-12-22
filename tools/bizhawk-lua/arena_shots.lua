-- Phase 9, EXP-038, palier 4 : les captures de référence dans d'autres arènes que le garage.
-- ROM USA.
--
-- Image : le même petit film que shots_film.lua (les jambes Standard : marche, sauts, airdash),
-- tourné dans d'autres décors. Le garage ouvre son arène de test, mais on change l'étiquette
-- sur la porte (option ARENAS de pickup_film.lua) : le jeu charge l'autre arène, avec son
-- lancement depuis le cube s'il en a un ; le film commence une fois les deux Robos sortis.
--
-- Sortie : traces/shots/leg_leg001_<arène>.log et traces/shots/leg_leg001_<arène>_<image>.png ;
-- comparées par crates/hadron-client/tests/arena_frames.rs. Le dossier traces/shots/ doit
-- exister, avec la liste des fiches (voir shots_film.lua).
-- Choix des arènes : ARENAS (liste), sinon une rue (030), la lave (009), la glace (013), les
-- tapis et le muret mobile (015).
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --fullscreen --lua=...\arena_shots.lua ...\rom\cra-usa.nds

ARENAS = ARENAS or { "stage030", "stage009", "stage013", "stage015" }
SWEEP_ONLY = SWEEP_ONLY or { "leg;leg001" }
SWEEP_LIST = "C:/hadron/traces/shots/sheets.txt"
SWEEP_OUT = "shots/"
SHOTS = true
dofile("C:/hadron/tools/bizhawk-lua/sweep_film.lua")
