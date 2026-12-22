-- Phase 9, EXP-038 : le film des captures de référence, avec les sommets de la puce 3D.
-- ROM USA. Lancé par l'assistant.
--
-- Image : shots_film.lua photographie l'écran à chaque image du film des jambes Standard ;
-- ici, en plus, on arrête l'émulateur une image sur deux et on recopie la liste des polygones
-- et des sommets que melonDS va dessiner (gpu3d_read.py, appelé par gpu3d.lua). Le jeu
-- dessine un pas toutes les deux images : un relevé par pas.
--
-- Film : pickup_film.lua en mode balayage, scène leg;leg001 (SWEEP_ONLY, liste
-- traces/shots/sheets.txt), options SWEEP_OUT = "shots/", SHOTS = true, VERTICES = 2 →
--   traces/shots/leg_leg001.log            le film (identique à celui de shots_film.lua)
--   traces/shots/leg_leg001_<image>.png    une capture par image
--   traces/shots/leg_leg001_vertices.log   un relevé toutes les VERTICES images (format en
--                                          tête de pickup_film.lua : lignes #, I, F, L, Y, W)
--   traces/shots/leg_leg001_vertices.err   sortie et erreurs de Python (vide si tout va bien)
-- Le relevé fait à la fin de l'image N décrit l'écran de la capture <N + 1>.
-- Le dossier traces/shots/ et sa liste doivent exister (voir shots_film.lua).
-- ATTENTION (2026-11-19) : chaque relevé appelle Python par os.execute, ce qui ouvre une
-- console Windows et arrête l'émulateur pendant la lecture ; à VERTICES = 2, les fenêtres
-- s'ouvrent en boucle et BizHawk tombe à 0 image/s (gênant pour le développeur). Premier
-- passage arrêté à l'image 4755 (161 relevés, assez pour vertex_colors.rs). Ne pas relancer
-- tel quel : passer d'abord à un lecteur Python unique, lancé une fois, qui reçoit les
-- demandes par fichier.
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" --fullscreen "--lua=C:/hadron/tools/bizhawk-lua/vertices_film.lua" "C:/hadron/rom/cra-usa.nds"

SWEEP_ONLY = SWEEP_ONLY or { "leg;leg001" }
SWEEP_LIST = "C:/hadron/traces/shots/sheets.txt"
SWEEP_OUT = "shots/"
SHOTS = true
VERTICES = VERTICES or 2
dofile("C:/hadron/tools/bizhawk-lua/sweep_film.lua")
