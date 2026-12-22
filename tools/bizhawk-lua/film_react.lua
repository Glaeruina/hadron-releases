-- film_play.lua avec le film de la réaction (EXP-022, relevé 2, react_film.lua) : sursauts,
-- DOWN, coups à terre, relevés, tirs en l'air ; l'IA de l'adversaire muette, les Robos posés
-- comme dans le relevé.
-- À lancer par le serveur (ou seul) ; côté client :
--   cargo run -p hadron-client -- --film traces/react_film.log --sync
FILM_TRACE = "C:/hadron/traces/react_film.log"
FILM_PLACE = true
FILM_MUTE = true
FILM_QUIET_BEFORE = true
dofile("C:/hadron/tools/bizhawk-lua/film_play.lua")
