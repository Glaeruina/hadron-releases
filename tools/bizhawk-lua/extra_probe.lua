-- Phase 8, sous-étape 2 : EXP-027, relevé 3. Qui lit `extra_count` (S + 0x3A2A) ? Sans
-- personne devant. ROM USA. Lancé par l'assistant.
--
-- `extra_count` = s16 [body + 0x1AE] + s16 [leg + 0x0C2] (`extra_bonus` des jambes, 1 pour
-- LG_PLUSONE et LG_RAYDARK) ; rôle [INCONNU]. À côté, S + 0x3A28 (`airdash_count`, airdashes
-- permis). Un guet de lecture sur chacun des deux demi-mots (2 guets seulement), pendant le
-- film d'anim_film.lua joué avec LG_PLUSONE (leg025) ; chaque instruction lectrice n'est notée
-- qu'une fois par mot, avec l'image, r14 et la valeur lue.
--
-- Sortie : traces/extra_probe.log
--   R;décalage;pc;r14;image;valeur
-- (le film lui-même va dans traces/extra_probe_film.log)

local BUS = "ARM9 System Bus"
local S = 0x021C0248
local out = assert(io.open("C:/hadron/traces/extra_probe.log", "w"))
local seen = {}
for _, offset in ipairs({ 0x3A28, 0x3A2A }) do
  event.on_bus_read(function()
    local pc = emu.getregister("ARM9 r15")
    local key = string.format("%X;%08X", offset, pc)
    if seen[key] then return end
    seen[key] = true
    out:write(string.format("R;%X;%08X;%08X;%d;%d\n", offset, pc, emu.getregister("ARM9 r14"),
      emu.framecount(), memory.read_s16_le(S + offset, BUS)))
    out:flush()
  end, S + offset, "Read" .. string.format("%X", offset))
end

LEG_OVERRIDE = "leg025"
OUT_OVERRIDE = "C:/hadron/traces/extra_probe_film.log"
dofile("C:/hadron/tools/bizhawk-lua/anim_film.lua")
