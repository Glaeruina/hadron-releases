-- Phase 9, sous-étape 5, EXP-046 palier 2 : le dessin des bombes, des pods et de leurs
-- explosions. ROM USA. Lancé par l'assistant, en une ou plusieurs instances de BizHawk.
--
-- Image : comme bullet_sweep.lua (balles), pour les fiches de bombe et de pod : le film type de
-- leur famille dans le balayage (pickup_film.lua, sweep_bomb / sweep_pod), arrêté toutes les
-- 10 images ; à chaque arrêt, la table des polygones et des sommets de melonDS (mode « dump »
-- de gpu3d_read.py, par le serveur Python caché de gpu3d.lua), puis une capture.
--
-- Plusieurs instances en parallèle : chaque instance est lancée avec SON script d'instance
-- (traces/bizhawk/parts/<nom>.lua, écrit avant le lancement), qui pose :
--   PROJECTILE_SHEETS = { "bomb;bomb001", "pod;pod001", … }   les fiches de cette instance
--   PART_NAME = "<nom>"                                         le nom de l'instance
-- puis fait dofile de ce fichier. Chaque instance a son dossier de serveur
-- (traces/bizhawk/gpu3d_<nom>, créé par gpu3d.lua) et GPU3D_MATCH = "<nom>.lua", un mot de la
-- ligne de commande de son EmuHawk : le serveur lit cet EmuHawk-là et pas les autres.
-- Sans script d'instance (PROJECTILE_SHEETS absent) : les six fiches du pilote.
--
-- Films types (images de bomb_bomb001.log et pod_pod001.log) : bombe : R à 4443, vol, R tenu
-- (visée) de 4595 à 4634, relâché, saut à 4785, R en l'air à 4801, vol jusqu'à ≈ 4955 ; pod :
-- L à 4443, vol, saut à 4645, L en l'air à 4665, jusqu'à 4867.
--
-- Sortie (dossier traces/probe/projectile_sweep/, à créer avant : Lua ne crée pas de dossier) :
--   <famille>_<fiche>.log, <famille>_<fiche>_vertices.log (.err), <famille>_<fiche>_<N + 1>.png
-- Lancement d'une instance (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" --fullscreen "--lua=C:/hadron/traces/bizhawk/parts/<nom>.lua" "C:/hadron/rom/cra-usa.nds"

SWEEP_LIST = "C:/hadron/traces/shots/sheets.txt"
SWEEP_ONLY = PROJECTILE_SHEETS or {
  "bomb;bomb001", "bomb;bomb031", "bomb;bomb004", "pod;pod001", "pod;pod036", "pod;pod012",
}
SWEEP_OUT = "probe/projectile_sweep/"
SHOTS = true
-- Toutes les 10 images (20 au pilote : les explosions de pod passaient entre deux relevés),
-- du départ du premier tir à la fin du plus long film ; ≈ 15 Mo par fiche.
VERTICES_AT, SHOTS_AT = {}, {}
for n = 4449, 4949, 10 do
  VERTICES_AT[#VERTICES_AT + 1] = n
  SHOTS_AT[#SHOTS_AT + 1] = n + 1
end
VERTICES_MODE = "dump"
local part = PART_NAME or "projectile_sweep"
GPU3D_SERVER = "C:/hadron/traces/bizhawk/gpu3d_" .. part
GPU3D_MATCH = part .. ".lua"
dofile("C:/hadron/tools/bizhawk-lua/sweep_film.lua")
