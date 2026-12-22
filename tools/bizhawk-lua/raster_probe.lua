-- Phase 9, EXP-038, palier 3 : de quoi essayer notre rastériseur (hadron-raster, ADR-0012)
-- seul, contre l'écran de la DS. ROM USA. Lancé par l'assistant.
--
-- Image : on rejoue le film des jambes Standard (comme vertices_film.lua), mais on n'arrête
-- l'émulateur que 5 fois. À chaque arrêt, un seul appel Python (gpu3d_read.py full) recopie
-- tout ce que la puce 3D va dessiner : polygones et sommets, registres du dessin, et la
-- mémoire vidéo telle que la puce la voit (textures et palettes). On photographie l'écran de
-- l'image suivante, celui que ces polygones produisent.
--
-- Les 5 images N (relevé à la fin de N, écran = capture N + 1), choisies d'après
-- traces/shots/leg_leg001.log et l'état de notre Robo (S + 0x48) de
-- traces/shots/leg_leg001_vertices.log ; toutes paires, comme les relevés de vertices_film
-- (le jeu dessine un pas toutes les deux images) :
--   4440  au repos (état 5), avant la marche (« vers la droite » à 4443)
--   4466  en marche vers la droite (état 0)
--   4524  en saut, montée (état 4, hauteur ≈ 72 000)
--   4604  en airdash (état 26)
--   4734  en fin de chute longue (état 4, hauteur ≈ 35 000, juste avant de toucher le sol)
--
-- Sortie :
--   traces/probe/leg_leg001.log            le film (doit être identique à
--                                          traces/shots/leg_leg001.log : cmp)
--   traces/probe/raster_probe.log          les 5 relevés (lignes #, I, B, F, L, Y, W, R, V :
--                                          format en tête de pickup_film.lua et de
--                                          gpu3d_read.py)
--   traces/probe/raster_probe.err          sortie et erreurs de Python (vide si tout va bien)
--   traces/probe/vram/<N>_tex.bin, <N>_pal.bin, <N>_banks.bin  (voir gpu3d_read.py)
--   traces/probe/leg_leg001_<N + 1>.png    l'écran décrit par le relevé N
-- Les dossiers traces/probe/ et traces/shots/sheets.txt doivent exister (Lua ne crée pas de
-- dossier ; Python crée vram/).
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" --fullscreen "--lua=C:/hadron/tools/bizhawk-lua/raster_probe.lua" "C:/hadron/rom/cra-usa.nds"

SWEEP_ONLY = { "leg;leg001" }
SWEEP_LIST = "C:/hadron/traces/shots/sheets.txt"
SWEEP_OUT = "probe/"
SHOTS = true
SHOTS_AT = { 4441, 4467, 4525, 4605, 4735 }
VERTICES_AT = { 4440, 4466, 4524, 4604, 4734 }
VERTICES_MODE = "full"
VERTICES_LOG = "C:/hadron/traces/probe/raster_probe.log"
VERTICES_ERR = "C:/hadron/traces/probe/raster_probe.err"
VERTICES_VRAM = "C:/hadron/traces/probe/vram"
dofile("C:/hadron/tools/bizhawk-lua/sweep_film.lua")
