-- Phase 9, sous-étape 5 (EXP-053, palier 4, relevé 2) : ce que la puce 3D dessine pendant le
-- lancement, dans quatre arènes à cube, scène « gauche » (visée à gauche, A martelé 2/2 dans
-- le dé). ROM USA. Lancé par l'assistant.
--
-- Pourquoi : dans stage001, « gauche » fait tomber notre dé sur le smiley rouge (face 1,
-- DICE_TOP, EXP-034), dont le dessin n'a jamais été comparé au jeu (essai du développeur :
-- « l'animation ne se joue pas correctement ») ; stage014, stage022 et stage033 posent le
-- canon ailleurs (repère nul_cannon) et font atterrir les dés sur d'autres sols. La fiche de
-- stage001 est réécrite au vol par launch_film.lua (EXP-036) : l'adversaire reste TF_01.
--
-- Même méthode et mêmes lignes que cube_draw.lua (voir son en-tête), jeu de moments réduit,
-- plus les tours où un Robo éclot encore après la fin de l'animation du dé (pose_*).
--
-- Sortie : traces/cube_draw/cube_draw2.log (scènes stage001_gauche, stage014_gauche…),
-- captures traces/cube_draw/<scène>_<image>.png, mémoire vidéo traces/cube_draw/vram/ ;
-- journaux de launch_film : traces/launch_film_<arène>_draw2.log.
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/cube_draw2.lua" "C:/hadron/rom/cra-usa.nds"

CUBE_DRAW_NAME = "cube_draw2"
CUBE_DRAW_LIGHT = true
LAUNCH_FILM_ARENAS = { "stage001", "stage014", "stage022", "stage033" }
LAUNCH_FILM_SCENES = { "gauche" }
LAUNCH_FILM_SUFFIX = "_draw2"
CUBE_DRAW_SCENES = {}
for _, arena in ipairs(LAUNCH_FILM_ARENAS) do
  CUBE_DRAW_SCENES[#CUBE_DRAW_SCENES + 1] = arena .. "_gauche"
end
dofile("C:/hadron/tools/bizhawk-lua/cube_draw.lua")
