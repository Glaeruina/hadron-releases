-- Phase 9, sous-étape 5 (EXP-047, palier 4, relevé 4) : les débris d'une caisse qui casse, au
-- dessin. ROM USA. Lancé par l'assistant.
--
-- Image : la scène `dragon_caisse` de pickup_film.lua (EXP-026 : GU_DRAGON, gun009, Robos en
-- (−40, 0) et (40, 0), la caisse entre eux, cassée par la 2ᵉ balle) rejouée sous le nom
-- `gun_gun009`, avec la liste des polygones de la puce 3D relevée une image sur deux pendant
-- les tirs au sol et la vie des débris (4444 à 4700), et l'écran suivant photographié.
--
-- Sortie (dossier traces/probe/debris/, à créer avant : Lua ne crée pas de dossier) :
--   gun_gun009.log             le film
--   gun_gun009_vertices.log    les relevés (gpu3d.lua, mode dump, serveur Python)
--   gun_gun009_<N + 1>.png     l'écran décrit par le relevé N
-- Comparés par crates/hadron-client/tests/bullet_frames.rs (debris_draw_like_the_game).

PICKUP_SCENES = function(t)
  for _, s in ipairs(t.scenes) do
    if s.name == "dragon_caisse" then
      local copy = {}
      for k, v in pairs(s) do copy[k] = v end
      copy.name = "gun_gun009"
      copy.out = "probe/debris/gun_gun009.log"
      return { copy }
    end
  end
  error("scène dragon_caisse introuvable")
end
SWEEP_OUT = "probe/debris/"
SHOTS = true
VERTICES_AT, SHOTS_AT = {}, {}
for n = 4444, 4700, 2 do
  VERTICES_AT[#VERTICES_AT + 1] = n
  SHOTS_AT[#SHOTS_AT + 1] = n + 1
end
VERTICES_MODE = "dump"
GPU3D_SERVER = "C:/hadron/traces/bizhawk/gpu3d"
dofile("C:/hadron/tools/bizhawk-lua/pickup_film.lua")
