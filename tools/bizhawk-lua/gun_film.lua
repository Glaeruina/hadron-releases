-- Phase 8, sous-étape 2 (EXP-026) : les films d'autres pistolets. Sans personne devant. ROM USA.
-- Lancé par l'assistant.
--
-- Deux sortes de films :
--   - SHOT : le film du tir (shot_film.lua) avec le pistolet `GUN_OVERRIDE`
--     → traces/shot_film_<pistolet>.log (la caisse arrête vite les balles : peu de phases) ;
--   - scènes « pistolet » de pickup_film.lua (IA de l'adversaire muette, Robos posés sur une
--     ligne dégagée, pistolet équipé par la scène) → traces/pickup_<scène>.log.
--
-- Choisir ici :
local SHOT = nil         -- ex. "gun005" pour shot_film_gun005.log
local SCENES = { "spike" }

if SHOT then
  GUN_OVERRIDE = SHOT
  dofile("C:/hadron/tools/bizhawk-lua/shot_film.lua")
else
  PICKUP_ONLY = SCENES
  dofile("C:/hadron/tools/bizhawk-lua/pickup_film.lua")
end
