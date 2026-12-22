-- Phase 9, sous-étape 5 (EXP-047, palier 4, relevé 5) : ce que DrawArena passe au dessin des
-- débris d'une caisse. ROM USA. Lancé par l'assistant.
--
-- Image : la scène `dragon_caisse` de pickup_film.lua (comme debris_draw.lua, sans relevé de
-- la puce) ; un guet juste avant le dessin des débris (0x02025F94, NnsDrawModel) note leur
-- horloge, leur place, la rotation de base calculée et les angles de la caméra lus.
--
-- Sortie : traces/probe/debris/debris_probe.log (+ le film, sous le nom gun_gun009_probe)
--   Q;image;horloge A + 0x294;place A + 0x2C8 (3);rotation sp + 0xF4 (9);u16 r7 + 0x70;
--     u16 r7 + 0x72;échelle A + 0x298 (3)        (décimal)

local BUS = "ARM9 System Bus"
local OUT = "C:/hadron/traces/probe/debris/debris_probe.log"
local probe = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function s32(a) return memory.read_s32_le(a, BUS) end

event.on_bus_exec(function()
  local a, sp, cam = reg(10), reg(13), reg(7)
  local out = { "Q", emu.framecount(), s32(a + 0x294) }
  for k = 0, 2 do out[#out + 1] = s32(a + 0x2C8 + 4 * k) end
  for k = 0, 8 do out[#out + 1] = s32(sp + 0xF4 + 4 * k) end
  out[#out + 1] = memory.read_u16_le(cam + 0x70, BUS)
  out[#out + 1] = memory.read_u16_le(cam + 0x72, BUS)
  for k = 0, 2 do out[#out + 1] = s32(a + 0x298 + 4 * k) end
  probe:write(table.concat(out, ";"), "\n")
  probe:flush()
end, 0x02025F94, "DebrisDraw")

PICKUP_SCENES = function(t)
  for _, s in ipairs(t.scenes) do
    if s.name == "dragon_caisse" then
      local copy = {}
      for k, v in pairs(s) do copy[k] = v end
      copy.name = "gun_gun009_probe"
      copy.out = "probe/debris/gun_gun009_probe.log"
      return { copy }
    end
  end
  error("scène dragon_caisse introuvable")
end
dofile("C:/hadron/tools/bizhawk-lua/pickup_film.lua")
