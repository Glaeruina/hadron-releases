-- Phase 8, sous-étape 6, palier 4 (EXP-036, relevé 19) : les msh_dmg animés de stage034
-- (objet 2, grand plan de 300 × 300) ou de stage035 (objets 2 à 4), par pillar_probe.lua,
-- guet sur la translation (+0x74 : ces arènes n'ont pas d'animation de visibilité).
-- DMG_ARENA = "stage034" (défaut) ou "stage035" (posé par dmg_probe_035.lua).
-- ROM USA. Lancé par l'assistant.
--
-- Sortie : traces/dmg_probe_<arène>.log (mêmes lignes que pillar_probe.lua)

local arena = DMG_ARENA or "stage034"
PILLAR_ARENA = arena
PILLAR_OBJECTS = (arena == "stage035") and { 2, 3, 4 } or { 2 }
PILLAR_GUARD = 0x74
PILLAR_WATCH = 4000
PILLAR_OUT = "dmg_probe_" .. arena .. ".log"
dofile("C:/hadron/tools/bizhawk-lua/pillar_probe.lua")
