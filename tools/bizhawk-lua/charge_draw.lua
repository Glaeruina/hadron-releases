-- Phase 9, sous-étape 5 (EXP-049, relevé 2) : la lueur rouge de l'attaque chargée, au dessin.
-- ROM USA. Lancé par l'assistant.
--
-- Image : la scène `charge_loin` de pickup_film.lua (EXP-031 : SP_07, X hors de portée, les
-- trois phases entières sans touche) rejouée sous le nom `gun_gun001` (son équipement par
-- défaut), avec la liste des polygones de la puce 3D relevée une image sur deux de 4440 à
-- 4600, et l'écran suivant photographié.
--
-- Sortie (dossier traces/probe/charge/, à créer avant) :
--   gun_gun001.log, gun_gun001_vertices.log, gun_gun001_<N + 1>.png
-- Comparés par crates/hadron-client/tests/bullet_frames.rs (charge_glow_draws_like_the_game).

PICKUP_SCENES = function(t)
  for _, s in ipairs(t.scenes) do
    if s.name == "charge_loin" then
      local copy = {}
      for k, v in pairs(s) do copy[k] = v end
      copy.name = "gun_gun001"
      copy.out = "probe/charge/gun_gun001.log"
      return { copy }
    end
  end
  error("scène charge_loin introuvable")
end
SWEEP_OUT = "probe/charge/"
SHOTS = true
VERTICES_AT, SHOTS_AT = {}, {}
for n = 4440, 4600, 2 do
  VERTICES_AT[#VERTICES_AT + 1] = n
  SHOTS_AT[#SHOTS_AT + 1] = n + 1
end
VERTICES_MODE = "dump"
GPU3D_SERVER = "C:/hadron/traces/bizhawk/gpu3d"
dofile("C:/hadron/tools/bizhawk-lua/pickup_film.lua")
