-- Phase 6, palier 2 (EXP-018, relevé 5) : le suivi du sol d'UpdateRobo (0x020F93C0-0x020F96E0),
-- pour vérifier notre fonction Rust pas par pas. Sans personne devant. ROM USA.
-- Départ : combat-depart.State (garage) ; R ouvre l'arène de test (stage018).
-- Parcours : saut sur place, airdash, puis caisse : saut dessus, marche dessus, descente.
--
-- Sortie : traces/ground_trace.log (décimaux signés), pour les deux Robos (colonne S) :
--   G;image;S;position (3);élan (3);drapeau S+1;état S+4;haut du fil [sp+0x200];
--     [sp+0x58] (hauteur de bulle − rayon);gravité r11;chute de référence [r7+0x44]
--                                                            entrée (0x020F93C0)
--   g;image;S;position (3);élan (3);drapeau;normale du sol S+0xB8 (3);intensité S+0x38;
--     airdashes s8 S+3;poussée S+0xA0 (3);S+0x3C;S+0x40;S+0x44;S+0x64   sortie (0x020F96E4)
--   K;image;touches tenues
--   T;image;position (3)                                    téléportation de notre Robo
--   #;repère;image
--
-- Lancement : par le serveur (server.lua), ou seul :
--   EmuHawk.exe --lua=...\ground_trace.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/ground_trace.log"
local BUS = "ARM9 System Bus"

local A, R = { A = true }, { Right = true }
local RA = { Right = true, A = true }
local L = { Left = true }
-- Une entrée avec un 4ᵉ champ téléporte d'abord notre Robo à cette position (x, y, z en
-- virgule fixe), en écrivant S + 0x70 : on se place au-dessus de la caisse ou d'un muret
-- sans dépendre de la caméra.
local SEQUENCE = {
  { "saut", A, 14 }, { "air", {}, 4 }, { "airdash", A, 2 }, { "repos", {}, 60 },
  { "chute_caisse", {}, 40, { 0, 0x50000, 0 } }, { "descente", R, 30 }, { "repos", {}, 30 },
  { "chute_muret", {}, 40, { -0x25800, 0x50000, -0x25800 } }, { "descente2", L, 30 },
  { "repos", {}, 30 },
}
local S = 0x021C0248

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
  local s, sp = reg(9), reg(13)
  log:write(table.concat({ "G", emu.framecount(), s, vec(s + 0x70), vec(s + 0x7C),
    memory.read_u8(s + 1, BUS), s8(s + 4), s32(u32(sp + 0x200)), s32(u32(sp + 0x58)),
    s32(reg(11)), s32(u32(reg(7) + 0x44)) }, ";"), "\n")
end, 0x020F93C0, "GroundIn")
event.on_bus_exec(function()
  if not armed then return end
  local s = reg(9)
  log:write(table.concat({ "g", emu.framecount(), s, vec(s + 0x70), vec(s + 0x7C),
    memory.read_u8(s + 1, BUS), vec(s + 0xB8), s32(u32(s + 0x38)), s8(s + 3), vec(s + 0xA0),
    s32(u32(s + 0x3C)), s32(u32(s + 0x40)), s32(u32(s + 0x44)), s32(u32(s + 0x64)) }, ";"),
    "\n")
end, 0x020F96E4, "GroundOut")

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
    for i, c in ipairs(move[4]) do
      memory.write_s32_le(S + 0x70 + 4 * (i - 1), c, BUS)
    end
    log:write("T;", emu.framecount(), ";", table.concat(move[4], ";"), "\n")
  end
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
