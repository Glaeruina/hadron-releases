-- Phase 10, sous-étape 10.3 (EXP-061) : le lancement (launch_film.lua) avec le cerveau de
-- l'adversaire à chaque tour (lignes AI). ROM USA. Lancé par l'assistant.
--
-- Sans variable : stage001, les cinq scènes de référence, profil du jeu (cmd002)
--   → traces/launch_film_stage001_ai.log.
-- HADRON_PROFILE=<fiche commander> (et HADRON_ARENA=<arène>, stage001 par défaut) : l'adversaire
-- prend ce profil (LAUNCH_FILM_PROFILE), scènes rien et gauche
--   → traces/launch_film_<arène>_ai_<fiche>.log.

LAUNCH_FILM_AI = true
-- Les pistolets des deux Robos (lignes G et g), pour les films de combat (EXP-062).
LAUNCH_FILM_GUN = os.getenv("HADRON_COMBAT") ~= nil
LAUNCH_FILM_POD = LAUNCH_FILM_GUN
LAUNCH_FILM_SUFFIX = "_ai"
local profile = os.getenv("HADRON_PROFILE")
local arena = os.getenv("HADRON_ARENA")
-- HADRON_OBJECT=<numéro> (10.4, EXP-062) : un objet de collision suivi à chaque tour (lignes Q de
-- launch_film.lua, LAUNCH_FILM_OBJECT).
local object = os.getenv("HADRON_OBJECT")
if object == "all" then
  LAUNCH_FILM_OBJECT = {}
  for o = 0, 15 do LAUNCH_FILM_OBJECT[#LAUNCH_FILM_OBJECT + 1] = o end
elseif object then
  LAUNCH_FILM_OBJECT = tonumber(object)
end
if arena then LAUNCH_FILM_ARENAS = { arena } end
if profile then
  LAUNCH_FILM_PROFILE = profile
  LAUNCH_FILM_SUFFIX = "_ai_" .. profile
  LAUNCH_FILM_SCENES = { "rien", "gauche" }
end
-- HADRON_COMBAT=1 (10.4, EXP-062) : la scène « combat » seule (le lancement, puis un combat
-- contre l'IA du jeu) → traces/launch_film_<arène>_ai_combat[_<fiche>].log (avec HADRON_PROFILE,
-- l'adversaire garde son corps et ses pièces, seul son profil change).
-- HADRON_SCENE=armes (10.4, palier 4d2) : la scène « armes » à la place de « combat » (bombes et
-- pods qui partent) → traces/launch_film_<arène>_ai_armes[_<fiche>].log.
if os.getenv("HADRON_COMBAT") then
  local scene = os.getenv("HADRON_SCENE") or "combat"
  LAUNCH_FILM_SCENES = { scene }
  LAUNCH_FILM_SUFFIX = "_ai_" .. scene .. (profile and ("_" .. profile) or "")
end
-- HADRON_FOE=<fiche commander> (clôture de la Phase 10) : l'adversaire entier échangé, corps et
-- pièces compris (LAUNCH_FILM_FOE) → traces/launch_film_<arène>_ai_<scène>_foe_<fiche>.log. Le
-- jeu prend aussi l'arène de la fiche : la donner par HADRON_ARENA pour que le fichier porte son
-- nom (la ligne « pièces » note l'arène chargée ; le juge la vérifie).
-- HADRON_OUR_GUN=<fiche gun> : notre pistolet échangé (LAUNCH_FILM_OUR_GUN) → suffixe _gun_<fiche>.
-- HADRON_WATCH_POD=1 : la sonde des écritures de la charge du pod de l'adversaire (lignes W).
local foe = os.getenv("HADRON_FOE")
if foe then
  LAUNCH_FILM_FOE = foe
  LAUNCH_FILM_SUFFIX = (LAUNCH_FILM_SUFFIX or "_ai") .. "_foe_" .. foe
end
local our_gun = os.getenv("HADRON_OUR_GUN")
if our_gun then
  LAUNCH_FILM_OUR_GUN = our_gun
  LAUNCH_FILM_SUFFIX = (LAUNCH_FILM_SUFFIX or "_ai") .. "_gun_" .. our_gun
end
LAUNCH_FILM_WATCH_POD = os.getenv("HADRON_WATCH_POD") ~= nil
dofile("C:/hadron/tools/bizhawk-lua/launch_film.lua")
