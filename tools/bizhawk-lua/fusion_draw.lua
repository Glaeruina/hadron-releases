-- Phase 9, sous-étape 5 (EXP-051, relevé 1) : la Fusion pure au dessin.
-- ROM USA. Lancé par l'assistant.
--
-- Image : la scène `fusion` de pickup_film.lua (EXP-032 : SP_07, jauge pleine, toucher, la
-- scène, trois tirs, une marche, un saut, toute la fusion puis l'après-fusion) rejouée sous le
-- nom `gun_gun001` (son équipement par défaut), avec la liste des polygones de la puce 3D
-- relevée :
--   - pendant la scène (4447 à 4580), une image sur deux (pour le palier 2) ;
--   - pendant la fusion dans l'arène (4580 à 5440), toutes les 8 images ;
--   - autour de la fin de la fusion (5440 à 5470), une image sur deux ;
--   - pendant l'après-fusion (5470 à 5850), toutes les 20 images ;
-- et l'écran suivant photographié.
--
-- Sortie (dossier traces/probe/fusion/, à créer avant) :
--   gun_gun001.log, gun_gun001_vertices.log, gun_gun001_<N + 1>.png
-- Comparés par crates/hadron-client/tests/bullet_frames.rs (fusion_draws_like_the_game).

PICKUP_SCENES = function(t)
  for _, s in ipairs(t.scenes) do
    if s.name == "fusion" then
      local copy = {}
      for k, v in pairs(s) do copy[k] = v end
      copy.name = "gun_gun001"
      copy.out = "probe/fusion/gun_gun001.log"
      return { copy }
    end
  end
  error("scène fusion introuvable")
end
SWEEP_OUT = "probe/fusion/"
SHOTS = true
VERTICES_AT, SHOTS_AT = {}, {}
local function every(from, to, step)
  for n = from, to, step do
    VERTICES_AT[#VERTICES_AT + 1] = n
    SHOTS_AT[#SHOTS_AT + 1] = n + 1
  end
end
every(4447, 4579, 2)
every(4580, 5432, 8)
every(5440, 5470, 2)
every(5480, 5840, 20)
VERTICES_MODE = "dump"
GPU3D_SERVER = "C:/hadron/traces/bizhawk/gpu3d"
dofile("C:/hadron/tools/bizhawk-lua/pickup_film.lua")
