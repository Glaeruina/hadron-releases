-- Phase 8, sous-étape 1, pas 4 : EXP-025, relevé 3. Le film de l'animation (anim_film.lua :
-- marche, course, sauts, airdash, tirs) joué avec un autre corps, équipé par equip_body.lua.
-- Sans personne devant. ROM USA. Lancé par l'assistant.
--
-- Le corps est lu dans traces/bizhawk/body.txt (une ligne : LR_01…), écrit par l'assistant avant
-- chaque lancement ; le film va dans traces/body_film_<corps>.log.

local f = assert(io.open("C:/hadron/traces/bizhawk/body.txt", "r"),
  "traces/bizhawk/body.txt absent")
local body = f:read("l")
f:close()
assert(body and body:match("^[A-Z][A-Z]_%d%d$"), "nom de corps invalide : " .. tostring(body))

BODY_OVERRIDE = body
OUT_OVERRIDE = "C:/hadron/traces/body_film_" .. body .. ".log"
dofile("C:/hadron/tools/bizhawk-lua/anim_film.lua")
