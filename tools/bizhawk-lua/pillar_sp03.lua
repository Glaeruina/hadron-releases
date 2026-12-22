-- EXP-036, relevé 27 : un pilier de feu de stage027 qui sort sous SP_03 (corps « stable »,
-- body + 0x1FA = 1 : ses lectures du drapeau dmg sont sautées). Même scène que pillar_film.lua
-- (notre Robo posé en (0 ; 0,1 ; 30), IA adverse muette), corps SP_03. Témoignage du
-- développeur : SP_03 flotte, les flaques de lave ne le touchent pas ; et les colonnes ?
-- ROM USA. Lancé par l'assistant.
--
-- Sortie : traces/launch_film_stage027_pilier_sp03.log

dofile("C:/hadron/tools/bizhawk-lua/body_sp03.lua")
LAUNCH_FILM_ARENAS = { "stage027" }
LAUNCH_FILM_SCENES = { "lave" }
LAUNCH_FILM_SUFFIX = "_pilier_sp03"
LAUNCH_FILM_PLACE = { 0, 410, 122880 }
LAUNCH_FILM_FRAMES = 1100
LAUNCH_FILM_MUTE = true
dofile("C:/hadron/tools/bizhawk-lua/launch_film.lua")
