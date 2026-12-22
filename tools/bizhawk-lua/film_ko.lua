-- film_play.lua avec le film du KO (EXP-023, relevé 4, ko_film.lua) : au garage, drapeau
-- « pas de KO » baissé et l'adversaire à 100 PV (retouches refaites), IA de l'adversaire
-- muette, Robos posés comme dans le relevé ; KO, ralenti, fondu au blanc.
-- À lancer par le serveur (ou seul) ; côté client :
--   cargo run -p hadron-client -- --film traces/ko_film.log --sync
FILM_TRACE = "C:/hadron/traces/ko_film.log"
FILM_PLACE = true
FILM_MUTE = true
FILM_QUIET_BEFORE = true
FILM_POKES = true
dofile("C:/hadron/tools/bizhawk-lua/film_play.lua")
