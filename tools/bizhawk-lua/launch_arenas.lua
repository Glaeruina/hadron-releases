-- Phase 8, sous-étape 6, palier 1 (EXP-036, relevé 2) : le lancement depuis le cube dans
-- d'autres arènes, par launch_film.lua (vrai combat, nom de la fiche réécrit au vol). ROM USA.
-- Lancé par l'assistant.
--
-- Arènes choisies : 014 (canon loin, en z = 49 ; départs en diagonale), 016 (repères rangés
-- sous une autre case de matrice), 022 (canon au sol, décentré), 033 (départs à 54,5 de haut).
-- Deux scènes chacune : rien, gauche.
--
-- Sortie : traces/launch_film_<arène>.log (format de launch_film.lua).

LAUNCH_FILM_ARENAS = { "stage014", "stage016", "stage022", "stage033" }
LAUNCH_FILM_SCENES = { "rien", "gauche" }
dofile("C:/hadron/tools/bizhawk-lua/launch_film.lua")
