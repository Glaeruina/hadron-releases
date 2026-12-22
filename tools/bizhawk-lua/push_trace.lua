-- Phase 6 (EXP-018, relevé 7) : la bulle repoussée. En marchant, le balayage arrête toujours
-- la bulle avant le décor : elle ne s'y enfonce jamais, et ce chemin du code n'avait jamais
-- été parcouru. On téléporte donc notre Robo à moitié dans le décor (écriture de S + 0x70) :
-- contre le mur, contre le flanc de la caisse, contre son arête, dans le coin de l'arène.
-- Sans personne devant. ROM USA. Départ : combat-depart.State ; R ouvre l'arène de test.
--
-- Sortie : traces/push_trace.log (décimaux signés), pour les deux Robos :
--   P, U, Q : comme slide_trace.lua (avant IntegrateMotion, après, après le glissement)
--   V;image;départ (3);arrivée (3);rayon;r14                   entrée du balayage (0x0202EF00)
--   v;image;réponse;20 mots du monde en + 0x87FC;11 mots en + 0x8894   sortie (0x0202F630)
--   (V et v ont les colonnes des lignes S et s de world_trace.lua)
--   T;image;position (3)                                       téléportation de notre Robo
--   #;repère;image
--
-- Lancement : par le serveur (server.lua), ou seul :
--   EmuHawk.exe --lua=...\push_trace.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/push_trace.log"
local BUS = "ARM9 System Bus"
local S = 0x021C0248
local FLOOR = 410

local L = { Left = true }
-- Le 4ᵉ champ : (x, z) où téléporter notre Robo, au sol, avant le mouvement.
local SEQUENCE = {
  { "mur", {}, 20, { -0x4E000, 0 } }, { "mur_marche", L, 20 },
  { "caisse_flanc", {}, 20, { -0x8800, 0 } },
  { "caisse_arete", {}, 20, { -0x9000, -0x9000 } },
  { "coin", {}, 20, { -0x4D000, -0x4D000 } },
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
local function words(addr, n)
  local out = {}
  for i = 0, n - 1 do out[#out + 1] = s32(u32(addr + 4 * i)) end
  return table.concat(out, ";")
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
  local sp, s = reg(13), reg(9)
  log:write(table.concat({ "U", emu.framecount(), s, s32(u32(sp + 0x108)),
    vec(sp + 0x1FC), vec(sp + 0x1F0), vec(s + 0x70), vec(s + 0x7C) }, ";"), "\n")
end, 0x020F8C54, "SlideBubble")
event.on_bus_exec(function()
  if not armed then return end
  local s = reg(9)
  log:write(table.concat({ "Q", emu.framecount(), s, vec(s + 0x70), vec(s + 0x7C),
    vec(s + 0xAC) }, ";"), "\n")
end, 0x020F93C0, "SlideOut")

local sweep_world = nil
event.on_bus_exec(function()
  if not armed then return end
  sweep_world = reg(0)
  log:write(table.concat({ "V", emu.framecount(), vec(reg(1)), vec(reg(2)), s32(reg(3)),
    string.format("%08X", reg(14)) }, ";"), "\n")
end, 0x0202EF00, "SweepIn")
event.on_bus_exec(function()
  if sweep_world == nil then return end
  log:write(table.concat({ "v", emu.framecount(), s32(reg(0)), words(sweep_world + 0x87FC, 20),
    words(sweep_world + 0x8894, 11) }, ";"), "\n")
  sweep_world = nil
end, 0x0202F630, "SweepOut")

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
  if move[4] then
    local x, z = move[4][1], move[4][2]
    memory.write_s32_le(S + 0x70, x, BUS)
    memory.write_s32_le(S + 0x74, FLOOR, BUS)
    memory.write_s32_le(S + 0x78, z, BUS)
    log:write("T;", emu.framecount(), ";", x, ";", FLOOR, ";", z, "\n")
  end
  for _ = 1, move[3] do
    joypad.set(move[2])
    emu.frameadvance()
  end
end
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
