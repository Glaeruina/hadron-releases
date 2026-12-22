-- Phase 9, sous-étape 5 (EXP-047, palier 1, relevé 1) : l'horloge des animations de texture et
-- de matériau du décor, par launch_film.lua (vrai combat, nom de la fiche réécrit au vol), avec
-- LAUNCH_FILM_DECOR. ROM USA. Lancé par l'assistant.
--
-- Arènes : stage015 (tapis et lave : stg.nsbta ; le film de arena_frames.rs) et stage022
-- (stg.nsbta et stg.nsbma). Scène : rien (de Start à 200 images après la sortie des Robos).
--
-- Sortie : traces/launch_film_<arène>_decor.log (format de launch_film.lua, lignes Z et ZS).

LAUNCH_FILM_ARENAS = { "stage015", "stage022" }
LAUNCH_FILM_SCENES = { "rien" }
LAUNCH_FILM_SUFFIX = "_decor"
LAUNCH_FILM_DECOR = true
dofile("C:/hadron/tools/bizhawk-lua/launch_film.lua")
