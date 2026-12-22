-- film_play.lua avec le film de l'animation (EXP-019, relevé 14, anim_film.lua) : sauts,
-- airdash, marche, course, recul, côtés, tirs au sol et en l'air.
-- À lancer par le serveur ; côté client :
--   cargo run -p hadron-client -- --film traces/anim_film.log --sync
FILM_TRACE = "C:/hadron/traces/anim_film.log"
dofile("C:/hadron/tools/bizhawk-lua/film_play.lua")
