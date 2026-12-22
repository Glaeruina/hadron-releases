-- Phase 9, sous-étape 5, EXP-046 pas 1d : le dessin des balles de toutes les fiches de
-- pistolet. ROM USA. Lancé par l'assistant.
--
-- Image : comme bullet_draw.lua (pas 1b), mais pour les 72 fiches de pistolet de la liste du
-- balayage (traces/shots/sheets.txt, lignes « gun;… »), avec moins d'arrêts par fiche et sans
-- la mémoire vidéo : seulement la table des polygones et des sommets (mode « dump » de
-- gpu3d_read.py), lue par UN serveur Python caché (GPU3D_SERVER, gpu3d.lua) au lieu d'une
-- console par relevé.
--
-- Film type (pickup_film.lua, gun_shots) : B au sol à 4443 ou 4444, vol jusqu'à 4605 ; B en
-- l'air à 4613 ou 4614, vol jusqu'à 4795. Relevés à la fin des images N ci-dessous (le test
-- cherche le pas montré de N − 1 à N − 4, quelle que soit la parité du film), capture N + 1.
--
-- Sortie (dossiers traces/probe/bullet_sweep/ et traces/bizhawk/gpu3d/, à créer avant : Lua
-- ne crée pas de dossier) :
--   gun_<fiche>.log              le film (identique à traces/sweep/gun_<fiche>.log hors en-tête)
--   gun_<fiche>_vertices.log     les relevés (lignes #, I, F, L, Y, W)
--   gun_<fiche>_vertices.err     sortie et erreurs de Python (vide si tout va bien)
--   gun_<fiche>_<N + 1>.png      l'écran décrit par le relevé N
-- Comparé par crates/hadron-client/tests/bullet_frames.rs (every_gun_draws_like_the_game).
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" --fullscreen "--lua=C:/hadron/tools/bizhawk-lua/bullet_sweep.lua" "C:/hadron/rom/cra-usa.nds"

SWEEP_LIST = "C:/hadron/traces/shots/sheets.txt"
-- Toutes les fiches de pistolet de la liste (BULLET_ONLY = { "gun017", … } pour quelques-unes).
SWEEP_ONLY = {}
for line in io.lines(SWEEP_LIST) do
  local sheet = line:match("^gun;(%S+)")
  if sheet then
    local wanted = BULLET_ONLY == nil
    for _, g in ipairs(BULLET_ONLY or {}) do
      if g == sheet then wanted = true end
    end
    if wanted then SWEEP_ONLY[#SWEEP_ONLY + 1] = "gun;" .. sheet end
  end
end
SWEEP_OUT = "probe/bullet_sweep/"
SHOTS = true
-- Au sol : départ des balles, salves, vol, touches, arrêts ; en l'air : de même.
local AT = { 4449, 4455, 4463, 4473, 4489, 4515, 4619, 4627, 4641, 4669 }
VERTICES_AT, SHOTS_AT = {}, {}
for _, n in ipairs(AT) do
  VERTICES_AT[#VERTICES_AT + 1] = n
  SHOTS_AT[#SHOTS_AT + 1] = n + 1
end
VERTICES_MODE = "dump"
GPU3D_SERVER = "C:/hadron/traces/bizhawk/gpu3d"
dofile("C:/hadron/tools/bizhawk-lua/sweep_film.lua")
