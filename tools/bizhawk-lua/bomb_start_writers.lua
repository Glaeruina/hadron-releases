-- Phase 8, sous-étape 2 (EXP-028, côté Robo, pas 2) : qui écrit le point de départ de la bombe
-- (bombe + 0x3C, posé entre UpdateRobo et UpdateBomb) ? ROM USA. Comme aim_writers.lua
-- (EXP-019, relevé 8) pour le bout du canon. 3 guets d'écriture (les 3 mots du point).
-- Parcours : repos, marche, saut, R bref (une bombe).
--
-- Sortie : traces/bomb_start_writers.log
--   A;nom;adresse
--   W;image;point;mot;valeur;instruction (r15 − 8);r14;r0;r1;r2;r3;sp;pile (8 mots)
--      première écriture de chaque (mot, instruction, r14)
--   N;point;mot;instruction;r14;nombre d'écritures
--   #;repère;image
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --lua=...\bomb_start_writers.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/bomb_start_writers.log"
local BUS = "ARM9 System Bus"
local S = 0x021C0248
local BOMB = S + 0x2E2C

local SEQUENCE = {
  { "repos", {}, 20 },
  { "marche", { Down = true }, 30 }, { "repos", {}, 20 },
  { "saut", { A = true }, 2 }, { "air", {}, 30 }, { "repos", {}, 30 },
  { "R", { R = true }, 2 }, { "vol", {}, 60 },
}

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function u32(addr) return memory.read_u32_le(addr, BUS) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end

local armed = false
local seen, order = {}, {}

local function watch(name, base)
  log:write("A;", name, ";", hex(base), "\n")
  for word = 0, 2 do
    local addr = base + 4 * word
    event.on_bus_write(function(_, value)
      if not armed then return end
      local pc = (reg(15) - 8) & 0xFFFFFFFF
      local key = string.format("%s;%d;%08X;%08X", name, word, pc, reg(14))
      if seen[key] == nil then
        seen[key] = 0
        order[#order + 1] = key
        local sp = reg(13)
        local stack = {}
        for k = 0, 7 do stack[#stack + 1] = hex(u32(sp + 4 * k)) end
        log:write(table.concat({ "W", emu.framecount(), name, word,
          value and hex(value) or "?", hex(pc), hex(reg(14)), hex(reg(0)), hex(reg(1)),
          hex(reg(2)), hex(reg(3)), hex(sp), table.concat(stack, ",") }, ";"), "\n")
      end
      seen[key] = seen[key] + 1
    end, addr, name .. word)
  end
end

local mode, seen_one = nil, false
event.on_bus_exec(function()
  mode = reg(1)
  if mode == 1 then seen_one = true end
end, 0x020E8E64, "Modes")

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
joypad.set({ R = true })
emu.frameadvance()
joypad.set({ R = true })
emu.frameadvance()
local waited = 0
while not (seen_one and mode == 4) and waited < 900 do
  emu.frameadvance()
  waited = waited + 1
end
for _ = 1, 30 do emu.frameadvance() end

watch("depart", BOMB + 0x3C)
armed = true
log:write("#;début;", emu.framecount(), "\n")
for _, move in ipairs(SEQUENCE) do
  log:write("#;", move[1], ";", emu.framecount(), "\n")
  for _ = 1, move[3] do
    joypad.set(move[2])
    emu.frameadvance()
  end
end
log:write("#;fin;", emu.framecount(), "\n")
for _, key in ipairs(order) do log:write("N;", key, ";", seen[key], "\n") end
log:close()
client.exit()
