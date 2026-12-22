-- Phase 8, sous-étape 6, palier 3, pas 3e (EXP-036, relevé 14) : quand la bûche de stage033
-- (objet 11, msh_obj9) reçoit sa visibilité (+ 0x00) et sa place (+ 0x78, + 0x7C), par
-- rapport aux Robos (UpdateRobo, 0x020F5050). Depuis le garage, fiche réécrite au vol ;
-- A martelé jusqu'à la sortie des deux Robos, puis WATCH images sans toucher. ROM USA.
-- Lancé par l'assistant.
--
-- Sortie : traces/log_visibility.log
--   W;champ;pc;lr;nombre;première image;dernière image      un écrivain distinct
--   E;numéro;image;champ;valeur                              les SEQ premiers événements
--   U;numéro;image;robo                                      (après la sortie)
--   #;repère;image

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/log_visibility.log"
local BUS = "ARM9 System Bus"
local WORLD = 0x0221583C
local LOG = WORLD + 0x80 + 11 * 0x128
local ARENA = "stage033"
local WATCH = 1200
local SEQ = 4000

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end

event.on_bus_exec(function()
  if reg(0) ~= 12 then return end
  for i = 0, #ARENA do
    local c = (i < #ARENA) and string.byte(ARENA, i + 1) or 0
    memory.write_u8(reg(1) + i, c, BUS)
  end
end, 0x02096A20, "LoadPerform")

-- Les événements ne sont écrits qu'après la sortie des deux Robos.
local watching = false
local count = 0
local function event_line(text)
  if not watching or count >= SEQ then return end
  count = count + 1
  log:write(text(count), "\n")
end

local robos = {}
event.on_bus_exec(function()
  local s = reg(0)
  local n = nil
  for i, r in ipairs(robos) do
    if r == s then n = i end
  end
  if n == nil and #robos < 2 then
    robos[#robos + 1] = s
    n = #robos
  end
  event_line(function(k) return string.format("U;%d;%d;%d", k, emu.framecount(), n or 0) end)
end, 0x020F5050, "RoboIn")
local function out(n) return robos[n] and memory.read_u8(robos[n] + 2, BUS) == 3 end

local writers = {}
local function guard(name, addr)
  event.on_bus_write(function()
    local key = string.format("%s;%08X;%08X", name, reg(15), reg(14))
    local w = writers[key]
    if w == nil then
      writers[key] = { 1, emu.framecount(), emu.framecount() }
    else
      w[1] = w[1] + 1
      w[3] = emu.framecount()
    end
    -- La valeur écrite n'est en mémoire qu'après l'instruction : on note le champ seulement,
    -- la valeur est relue à la ligne suivante (ligne `V`, prise à chaque image).
    event_line(function(k) return string.format("E;%d;%d;%s", k, emu.framecount(), name) end)
  end, addr, "Log_" .. name)
end
guard("visible", LOG + 0x00)
guard("y", LOG + 0x78)

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
joypad.set({ R = true })
emu.frameadvance()
joypad.set({ R = true })
emu.frameadvance()
local waited = 0
while waited < 1800 and not (out(1) and out(2)) do
  joypad.set((waited % 4 < 2) and { A = true } or {})
  emu.frameadvance()
  waited = waited + 1
end
log:write("#;sortis;", emu.framecount(), "\n")
watching = true
for _ = 1, WATCH do
  -- V;image;+0x00;+0x74;+0x78;+0x7C : l'état de la bûche au début de chaque image.
  log:write(string.format("V;%d;%d;%d;%d;%d\n", emu.framecount(),
    memory.read_u32_le(LOG, BUS), memory.read_s32_le(LOG + 0x74, BUS),
    memory.read_s32_le(LOG + 0x78, BUS), memory.read_s32_le(LOG + 0x7C, BUS)))
  emu.frameadvance()
end
log:write("#;fin;", emu.framecount(), "\n")
for key, w in pairs(writers) do
  log:write("W;", key, ";", w[1], ";", w[2], ";", w[3], "\n")
end
log:close()
client.exit()
