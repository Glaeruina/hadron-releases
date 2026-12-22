-- Phase 9, sous-étape 5, EXP-046 pas 1b : ce que la puce 3D dessine pendant un tir. ROM USA.
-- Lancé par l'assistant.
--
-- Image : on rejoue le film « pistolet » du balayage (EXP-037 : un tir au sol, puis un tir en
-- l'air) pour trois pistolets, et on arrête l'émulateur à quelques images où des balles
-- volent. À chaque arrêt, gpu3d_read.py (mode full) recopie la table des polygones et des
-- sommets, les registres du dessin et la mémoire vidéo ; on photographie l'écran suivant.
--
-- Questions (projectiles.md) : le rang des balles et de leurs traînées dans la liste ;
-- POLYGON_ATTR du modèle (numéro 5 + n ?) et de la traînée (0x1F000080 | alpha << 16 ?) ; la
-- texture appliquée à la traînée (aucune n'est envoyée).
--
-- Pistolets : gun001 GU_BASIC (sans traînée), gun017 GU_V_LASER (traînée longue, k = 10 au
-- sol), gun009 GU_DRAGON (traînée k = 5). Film type (pickup_film.lua, gun_shots) : B au sol
-- à 4443, vol jusqu'à 4605, B en l'air à 4613, vol jusqu'à 4795 (images de gun_gun001.log).
-- Relevés à la fin des images N et N + 1 (le jeu dessine un pas toutes les deux images),
-- écran = capture de l'image suivante :
--   4450 4456 4462   premières balles au sol, salves qui se suivent
--   4470 4490 4520   balles plus loin, touche, balles arrêtées
--   4620 4632 4660   tir en l'air
--
-- Sortie (dossier traces/probe/bullets/, à créer avant : Lua ne crée pas de dossier) :
--   gun_<fiche>.log                le film (identique à traces/sweep/gun_<fiche>.log : cmp)
--   gun_<fiche>_vertices.log       les relevés (lignes #, I, B, F, L, Y, W, R, V)
--   gun_<fiche>_vertices.err       sortie et erreurs de Python (vide si tout va bien)
--   vram/gun_<fiche>/<N>_*.bin     mémoire vidéo (gpu3d_read.py)
--   gun_<fiche>_<N + 1>.png        l'écran décrit par le relevé N
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" --fullscreen "--lua=C:/hadron/tools/bizhawk-lua/bullet_draw.lua" "C:/hadron/rom/cra-usa.nds"

SWEEP_ONLY = { "gun;gun001", "gun;gun017", "gun;gun009" }
SWEEP_LIST = "C:/hadron/traces/shots/sheets.txt"
SWEEP_OUT = "probe/bullets/"
SHOTS = true
-- Les films de gun017 et gun009 commencent une image plus tard (B à 4444) : chaque relevé est
-- doublé (N et N + 1) pour tomber sur la bonne moitié de la paire dans les trois films.
local AT = { 4450, 4456, 4462, 4470, 4490, 4520, 4620, 4632, 4660 }
VERTICES_AT, SHOTS_AT = {}, {}
for _, n in ipairs(AT) do
  for d = 0, 1 do
    VERTICES_AT[#VERTICES_AT + 1] = n + d
    SHOTS_AT[#SHOTS_AT + 1] = n + d + 1
  end
end
VERTICES_MODE = "full"
VERTICES_VRAM = "C:/hadron/traces/probe/bullets/vram"
VERTICES_VRAM_SCENE = true
dofile("C:/hadron/tools/bizhawk-lua/sweep_film.lua")
