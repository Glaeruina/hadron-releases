-- Phase 8, sous-étape 2 : EXP-027, relevé 2. Le film de l'animation (anim_film.lua : marche,
-- course, sauts, airdash, tirs) joué avec d'autres jambes, équipées par equip_leg.lua ; notre
-- corps reste SP_07, sauf si un corps suit le nom des jambes. Sans personne devant. ROM USA.
-- Lancé par l'assistant.
--
-- traces/bizhawk/leg.txt (une ligne, écrite par l'assistant avant chaque lancement) : « leg009 »,
-- ou « leg025 LS_01 » (jambes et corps, EXP-027 relevé 3) ; le film va dans
-- traces/legs_film_<jambes>.log, ou traces/legs_film_<jambes>_<corps>.log.

local f = assert(io.open("C:/hadron/traces/bizhawk/leg.txt", "r"),
  "traces/bizhawk/leg.txt absent")
local line = f:read("l")
f:close()
local leg, body = line:match("^(leg%w%w%w)%s*([A-Z]*_?%d*)$")
assert(leg, "nom de jambes invalide : " .. tostring(line))

LEG_OVERRIDE = leg
local name = leg
if body and body ~= "" then
  assert(body:match("^[A-Z][A-Z]_%d%d$"), "nom de corps invalide : " .. body)
  BODY_OVERRIDE = body
  name = leg .. "_" .. body
end
OUT_OVERRIDE = "C:/hadron/traces/legs_film_" .. name .. ".log"
dofile("C:/hadron/tools/bizhawk-lua/anim_film.lua")
