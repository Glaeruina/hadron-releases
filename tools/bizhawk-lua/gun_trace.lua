-- Phase 7, sous-étape 1 (EXP-019, relevé 4) : relevé de référence du tir au Basic Gun, pour
-- tester hadron_sim pas à pas. Sans personne devant. ROM USA.
--
-- Image : cinq micros seulement (aucun guet de lecture ou d'écriture, pour ne pas ralentir
-- l'émulateur), qui ne notent que pour NOTRE pistolet et seulement pendant le tir. À l'entrée
-- et à la sortie d'UpdateGun, on photographie tout ce que la fonction lit et écrit : l'en-tête
-- du pistolet, le point de départ, le point visé, les 10 cases de balles, le générateur.
--
-- Parcours : celui de shot_probe.lua (R, attente du combat, 30 + 30 images, B bref à
-- l'image 4433), puis rien jusqu'à l'image LAST (fin de l'immobilisation vers 4518).
--
-- Sortie : traces/gun_trace.log (nombres en décimal signé, mots de 32 bits)
--   X;image;état S+0x48;S+4;S+0x22;S+0x24;position(3)          entrée d'UpdateRobo (notre Robo)
--   T;image;r1;r2;r3;appelant                                  début du tir (0x020FC0D4)
--   I;image;... / O;image;...                                  entrée / sortie d'UpdateGun :
--      générateur x ; pistolet +0x00..+0x3C (16 mots) ; départ [r1] (3) ; visé [[+0x2118]+4]
--      (3) ; notre position [[+0x2114]+4] (3) ; 10 cases × 12 mots (+0x00..+0x2C)
--   N;image;borne;appelant;générateur x avant                  RandNext pendant UpdateGun
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --fullscreen --lua=...\gun_trace.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/gun_trace.log"
local BUS = "ARM9 System Bus"
local S = 0x021C0248
local GUN = S + 0xD08        -- notre objet pistolet (relevé 2)
local RAND = 0x020C85B0      -- état du générateur (EXP-015)
local FIRST, LAST = 4430, 4530

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function u32(addr) return memory.read_u32_le(addr, BUS) end
local function i32(addr) return s32(u32(addr)) end
local function words(out, addr, n)
  for k = 0, n - 1 do out[#out + 1] = i32(addr + 4 * k) end
end
local function in_window()
  local f = emu.framecount()
  return f >= FIRST and f <= LAST
end

-- Photo complète de ce que lit et écrit UpdateGun.
local start = nil -- r1 à l'entrée (point de départ des balles)
local function gun_line(tag)
  local out = { tag, emu.framecount(), i32(RAND) }
  words(out, GUN, 16)
  words(out, start, 3)
  words(out, u32(GUN + 0x2118) + 4, 3)
  words(out, u32(GUN + 0x2114) + 4, 3)
  for slot = 0, 9 do words(out, GUN + 0x134 + 0x330 * slot, 12) end
  log:write(table.concat(out, ";"), "\n")
end

local inside = false
event.on_bus_exec(function()
  if reg(0) ~= GUN or not in_window() then return end
  inside = true
  start = reg(1)
  gun_line("I")
end, 0x020FC664, "GunIn")
event.on_bus_exec(function()
  if not inside then return end
  gun_line("O")
  inside = false
end, 0x020FD9CC, "GunOut")

event.on_bus_exec(function()
  if not inside then return end
  log:write(table.concat({ "N", emu.framecount(), s32(reg(0)), string.format("%08X", reg(14)),
    i32(RAND) }, ";"), "\n")
end, 0x0203FF74, "RandNext")

event.on_bus_exec(function()
  if reg(0) ~= GUN or not in_window() then return end
  log:write(table.concat({ "T", emu.framecount(), s32(reg(1)), s32(reg(2)), s32(reg(3)),
    string.format("%08X", reg(14)) }, ";"), "\n")
end, 0x020FC0D4, "GunStart")

event.on_bus_exec(function()
  if reg(0) ~= S or not in_window() then return end
  log:write(table.concat({ "X", emu.framecount(), i32(S + 0x48), memory.read_u8(S + 4, BUS),
    memory.read_s16_le(S + 0x22, BUS), memory.read_s16_le(S + 0x24, BUS), i32(S + 0x70),
    i32(S + 0x74), i32(S + 0x78) }, ";"), "\n")
end, 0x020F5050, "RoboIn")

-- Attente du combat : la caméra passe en mode 1 puis en mode 4 (comme les films).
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
for _ = 1, 60 do emu.frameadvance() end
log:write("#;B;", emu.framecount(), "\n")
for _ = 1, 2 do
  joypad.set({ B = true })
  emu.frameadvance()
end
while emu.framecount() <= LAST do emu.frameadvance() end
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
