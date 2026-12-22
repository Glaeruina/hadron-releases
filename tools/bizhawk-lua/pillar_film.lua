-- Phase 8, sous-étape 6, palier 4 (EXP-036, relevé 18) : un pilier de feu de stage027 qui sort
-- sous notre Robo. Scène « lave » de launch_film.lua (vrai combat, fiche réécrite au vol) :
-- notre Robo posé au-dessus du pilier msh_dmg1 (0 ; 0,1 ; 30), qui sort vers le 255ᵉ tour du
-- combat (relevé 17), puis plus aucune touche pendant 1 100 images. ROM USA. Lancé par l'assistant.
--
-- Sortie : traces/launch_film_stage027_pilier.log

LAUNCH_FILM_ARENAS = { "stage027" }
LAUNCH_FILM_SCENES = { "lave" }
LAUNCH_FILM_SUFFIX = "_pilier"
LAUNCH_FILM_PLACE = { 0, 410, 122880 }
LAUNCH_FILM_FRAMES = 1100
-- L'IA adverse muette : sinon elle tire sur notre Robo immobile (premier essai, image 4349).
LAUNCH_FILM_MUTE = true
dofile("C:/hadron/tools/bizhawk-lua/launch_film.lua")
