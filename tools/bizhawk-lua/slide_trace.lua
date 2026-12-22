-- Phase 6, palier 2 (EXP-018, relevé 4) : ce qu'UpdateRobo fait de la réponse du balayage
-- (le glissement, 0x020F8C54-0x020F93BC), pour vérifier notre fonction Rust pas par pas.
-- Sans personne devant. ROM USA. Départ : combat-depart.State (garage) ; R ouvre l'arène de
-- test (stage018). Parcours : mur de face, mur en diagonale, saut contre le mur, puis le
-- parcours de world_trace.lua (retour, caisse et son coin, saut sur la caisse).
--
-- Sortie : traces/slide_trace.log (décimaux signés), pour les deux Robos (colonne S) :
--   P;image;S;position (3);élan (3);drapeau S+1;état S+4      avant IntegrateMotion (0x020F8BBC)
--   U;image;S;rayon;centre de départ (3);centre d'arrivée (3);position (3);élan (3)
--                                     après la seconde bulle (0x020F8C54) : IntegrateMotion fait
--   Q;image;S;position (3);élan (3);normale du mur S+0xAC (3)  après le glissement (0x020F93C0)
--   K;image;touches tenues                                     à chaque image
--   #;repère;image
--
-- Lancement : par le serveur (server.lua), ou seul :
--   EmuHawk.exe --lua=...\slide_trace.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/slide_trace.log"
local BUS = "ARM9 System Bus"

local L, R = { Left = true }, { Right = true }
local RA = { Right = true, A = true }
local LU = { Left = true, Up = true }
local LA = { Left = true, A = true }
local SEQUENCE = {
  { "mur", L, 60 }, { "diagonale", LU, 40 }, { "repos", {}, 20 }, { "saut_mur", LA, 24 },
  { "repos", {}, 30 }, { "retour", R, 16 }, { "repos", {}, 20 },
  { "caisse", R, 70 }, { "repos", {}, 20 }, { "retour", L, 16 }, { "repos", {}, 20 },
  { "elan", R, 10 }, { "saut", RA, 16 }, { "dessus", R, 30 }, { "repos", {}, 40 },
}

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function u32(addr) return memory.read_u32_le(addr, BUS) end
local function vec(addr)
  return table.concat({ s32(u32(addr)), s32(u32(addr + 4)), s32(u32(addr + 8)) }, ";")
end
local function s8(addr)
  local v = memory.read_u8(addr, BUS)
  if v >= 0x80 then return v - 0x100 end
  return v
end

local armed = false
event.on_bus_exec(function()
  if not armed then return end
  local s = reg(9)
  log:write(table.concat({ "P", emu.framecount(), s, vec(s + 0x70), vec(s + 0x7C),
    memory.read_u8(s + 1, BUS), s8(s + 4) }, ";"), "\n")
end, 0x020F8BBC, "SlideIn")
event.on_bus_exec(function()
  if not armed then return end
  local sp = reg(13)
  local s = reg(9)
  log:write(table.concat({ "U", emu.framecount(), s, s32(u32(sp + 0x108)),
    vec(sp + 0x1FC), vec(sp + 0x1F0), vec(s + 0x70), vec(s + 0x7C) }, ";"), "\n")
end, 0x020F8C54, "SlideBubble")
event.on_bus_exec(function()
  if not armed then return end
  local s = reg(9)
  log:write(table.concat({ "Q", emu.framecount(), s, vec(s + 0x70), vec(s + 0x7C),
    vec(s + 0xAC) }, ";"), "\n")
end, 0x020F93C0, "SlideOut")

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
armed = true
log:write("#;début;", emu.framecount(), "\n")
for _, move in ipairs(SEQUENCE) do
  log:write("#;", move[1], ";", emu.framecount(), "\n")
  for _ = 1, move[3] do
    joypad.set(move[2])
    local keys = {}
    for k in pairs(move[2]) do keys[#keys + 1] = k end
    table.sort(keys)
    log:write("K;", emu.framecount(), ";", table.concat(keys, "+"), "\n")
    emu.frameadvance()
  end
end
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
