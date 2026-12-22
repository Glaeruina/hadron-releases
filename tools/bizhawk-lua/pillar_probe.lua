-- Phase 8, sous-étape 6, palier 4 (EXP-036, relevé 17) : les piliers de feu de stage027
-- (objets 2 à 4 = os du modèle des collisions, msh_dmg1 à msh_dmg3 : animés et éteints par le
-- décor ; l'objet 1, msh_area, n'a pas d'os du décor). Depuis le garage,
-- fiche réécrite au vol ; A martelé jusqu'à la sortie des deux Robos, puis WATCH images sans
-- toucher. Le monde est pris au premier balayage (0x0202EF00, r0). ROM USA. Lancé par l'assistant.
--
-- Sortie : traces/pillar_probe.log
--   E;n;image                                         le jeu écrit le mot +0x00 de l'objet 2
--                                                     (un par tour, avant les Robos)
--   S;n;objet;+0x00;+0x74;+0x78;+0x7C                 au même moment : les objets 2 à 4 tels
--                                                     que le tour n − 1 les a laissés
--   V;image;objet;+0x00;+0x74;+0x78;+0x7C             l'état des objets 2 à 4, à chaque image
--   #;repère;image

-- Réglages (relevé 19, `dmg_probe.lua`) : PILLAR_ARENA, PILLAR_OBJECTS (numéros d'objet du
-- jeu ; le guet porte sur le premier), PILLAR_GUARD (décalage guetté : +0x00 la visibilité,
-- écrite seulement avec une animation de visibilité ; +0x74 la translation, réécrite à chaque
-- tour pour un objet animé), PILLAR_WATCH, PILLAR_OUT (nom du fichier dans traces/). Sans
-- réglage : le relevé 17.
local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/" .. (PILLAR_OUT or "pillar_probe.log")
local BUS = "ARM9 System Bus"
local ARENA = PILLAR_ARENA or "stage027"
local OBJECTS = PILLAR_OBJECTS or { 2, 3, 4 }
local GUARD = PILLAR_GUARD or 0x00
local WATCH = PILLAR_WATCH or 4000

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end

event.on_bus_exec(function()
  if reg(0) ~= 12 then return end
  for i = 0, #ARENA do
    local c = (i < #ARENA) and string.byte(ARENA, i + 1) or 0
    memory.write_u8(reg(1) + i, c, BUS)
  end
end, 0x02096A20, "LoadPerform")

local world = nil
event.on_bus_exec(function()
  if world == nil then world = reg(0) end
end, 0x0202EF00, "SweepWorld")

local robos = {}
event.on_bus_exec(function()
  local s = reg(0)
  for _, r in ipairs(robos) do
    if r == s then return end
  end
  if #robos < 2 then robos[#robos + 1] = s end
end, 0x020F5050, "RoboIn")
local function out(n) return robos[n] and memory.read_u8(robos[n] + 2, BUS) == 3 end

-- Les écritures du mot +0x00 de l'objet 1 (un guet posé une fois le monde connu).
local watching, count, guarded = false, 0, false
local function guard()
  if guarded or world == nil then return end
  guarded = true
  event.on_bus_write(function()
    if not watching then return end
    count = count + 1
    log:write(string.format("E;%d;%d\n", count, emu.framecount()))
    -- Le tour précédent est fini : sa photo (le mot guetté n'est écrit qu'après ce guet).
    for _, obj in ipairs(OBJECTS) do
      local base = world + 0x80 + obj * 0x128
      log:write(string.format("S;%d;%d;%d;%d;%d;%d\n", count, obj,
        memory.read_u32_le(base, BUS), memory.read_s32_le(base + 0x74, BUS),
        memory.read_s32_le(base + 0x78, BUS), memory.read_s32_le(base + 0x7C, BUS)))
    end
  end, world + 0x80 + OBJECTS[1] * 0x128 + GUARD, "Pillar1Shown")
end

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
joypad.set({ R = true })
emu.frameadvance()
joypad.set({ R = true })
emu.frameadvance()
local waited = 0
while waited < 1800 and not (out(1) and out(2)) do
  joypad.set((waited % 4 < 2) and { A = true } or {})
  emu.frameadvance()
  guard()
  waited = waited + 1
end
log:write("#;sortis;", emu.framecount(), "\n")
log:write(string.format("#;monde;%08X\n", world or 0))
watching = true
for _ = 1, WATCH do
  for _, obj in ipairs(OBJECTS) do
    local base = world + 0x80 + obj * 0x128
    log:write(string.format("V;%d;%d;%d;%d;%d;%d\n", emu.framecount(), obj,
      memory.read_u32_le(base, BUS), memory.read_s32_le(base + 0x74, BUS),
      memory.read_s32_le(base + 0x78, BUS), memory.read_s32_le(base + 0x7C, BUS)))
  end
  emu.frameadvance()
end
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
