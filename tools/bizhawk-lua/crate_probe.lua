-- Phase 8, sous-étape 6, palier 5 (EXP-036, relevé 20) : la caisse que GU_DRAGON casse dans
-- l'arène de test (scène « dragon_caisse » de pickup_film.lua, EXP-026 relevé 4). Guets
-- d'écriture sur les PV (+0x1C), la poussée (+0x20) et le mot +0x00 des deux caisses de
-- stage018 (objets 8 et 9 = msh_wbox1, msh_wbox2). Le monde est pris au premier balayage
-- (0x0202EF00, r0). ROM USA. Lancé par l'assistant.
--
-- Sortie : traces/crate_probe.log (décimal signé)
--   W;image;objet;champ;pc;lr;+0x00;+0x1C;+0x20 (3)     après chaque écriture (lue à l'image
--                                                       suivante : ligne V)
--   V;image;objet;+0x00;+0x1C;+0x20 (3)                  l'état des caisses, à chaque image
--                                                       où il a changé
-- (plus traces/pickup_dragon_caisse.log, le film de la scène, réécrit à l'identique)

local BUS = "ARM9 System Bus"
local OUT = "C:/hadron/traces/crate_probe.log"
local CRATES = { 8, 9 }

local probe = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function s32(a) return memory.read_s32_le(a, BUS) end

local world = nil
local hooked = false
local function state(obj)
  local base = world + 0x80 + obj * 0x128
  return table.concat({ memory.read_u32_le(base, BUS), s32(base + 0x1C), s32(base + 0x20),
    s32(base + 0x24), s32(base + 0x28) }, ";")
end

local last = {}
local function hook()
  if hooked or world == nil then return end
  hooked = true
  for _, obj in ipairs(CRATES) do
    local base = world + 0x80 + obj * 0x128
    for _, field in ipairs({ 0x00, 0x1C, 0x20 }) do
      event.on_bus_write(function()
        probe:write(string.format("W;%d;%d;%X;%08X;%08X\n", emu.framecount(), obj, field,
          reg(15), reg(14)))
      end, base + field, "Crate" .. obj .. "_" .. field)
    end
  end
end

event.on_bus_exec(function()
  if world == nil then
    world = reg(0)
    hook()
  end
end, 0x0202EF00, "SweepWorld")

-- L'état des caisses, à chaque image où il change.
event.onframeend(function()
  if world == nil then return end
  for _, obj in ipairs(CRATES) do
    local now = state(obj)
    if last[obj] ~= now then
      probe:write(string.format("V;%d;%d;%s\n", emu.framecount(), obj, now))
      last[obj] = now
    end
  end
  probe:flush()
end, "CrateState")

PICKUP_ONLY = "dragon_caisse"
dofile("C:/hadron/tools/bizhawk-lua/pickup_film.lua")
