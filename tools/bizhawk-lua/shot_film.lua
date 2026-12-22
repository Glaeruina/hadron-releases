-- Phase 7, sous-étape 1 (EXP-019, relevé 5) : le tir côté Robo, en film. Sans personne devant.
-- ROM USA.
--
-- Image : un film (format de fall_film.lua : lignes C, D, K, X, rejouables par le client)
-- où notre Robo tire au repos, en marchant, en l'air, puis garde B enfoncé. On y ajoute :
--   - l'entrée et la sortie d'UpdateGun pour notre pistolet, au format de gun_trace.lua
--     (lignes I et O), pour que tests/gun_trace.rs vérifie aussi ces nouveaux cas ;
--   - les écrivains de S + 4 (sous-état) et S + 0x24 (compte à rebours) : 2 guets d'écriture
--     seulement, pour garder l'émulateur rapide.
--
-- Sortie : traces/shot_film.log
--   K, C, D : comme fall_film.lua
--   X;image;S;r3;position(3);élan(3);direction(3);vitesse;S+1;état S+0x48;s16 S+0x24;
--     s8 S+4;s16 S+0x22                                entrée d'UpdateRobo (notre Robo)
--   I;… / O;…                                          comme gun_trace.lua
--   T;image;mode;r2;r3;appelant                        début ou annulation du tir (0x020FC0D4)
--   R;image;décalage;instruction (r15);r14;mot après écriture (lu à la ligne X suivante)
--   #;repère;image
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --fullscreen --lua=...\shot_film.lua ...\rom\cra-usa.nds
--
-- Phase 8, sous-étape 2 (EXP-026) : le même film avec un autre pistolet. Un script de lancement
-- définit GUN_OVERRIDE (nom de fichier : "gun005") et fait `dofile` de celui-ci ; le pistolet
-- est équipé par equip_gun.lua, la sortie va dans traces/shot_film_<pistolet>.log.

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local GUN_FILE = GUN_OVERRIDE
local OUT = GUN_FILE and ("C:/hadron/traces/shot_film_" .. GUN_FILE .. ".log")
  or "C:/hadron/traces/shot_film.log"
if GUN_FILE then
  EQUIP_ONLY = true
  dofile("C:/hadron/tools/bizhawk-lua/equip_gun.lua")
end
local BUS = "ARM9 System Bus"
local S = 0x021C0248
local GUN = S + 0xD08
local RAND = 0x020C85B0

local B, D = { B = true }, { Down = true }
local SEQUENCE = {
  { "repos", {}, 30 },
  { "B bref", B, 2 }, { "tir au repos", {}, 100 },
  { "marche", D, 10 }, { "marche + B", { Down = true, B = true }, 2 },
  { "marche pendant le tir", D, 90 }, { "repos", {}, 30 },
  { "saut", { A = true }, 2 }, { "montée", {}, 6 }, { "B en l'air", B, 2 },
  { "tir en l'air", {}, 120 },
  { "B tenu", B, 150 }, { "repos", {}, 40 },
}

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function u32(addr) return memory.read_u32_le(addr, BUS) end
local function i32(addr) return s32(u32(addr)) end
local function vec(addr) return table.concat({ i32(addr), i32(addr + 4), i32(addr + 8) }, ";") end
local function words(addr)
  local out = {}
  for i = 0, 0x98 - 4, 4 do out[#out + 1] = i32(addr + i) end
  return table.concat(out, ";")
end
local function robo(addr)
  return table.concat({ i32(addr + 0x70), i32(addr + 0x74), i32(addr + 0x78), i32(addr + 0x324) }, ";")
end
local function append_words(out, addr, n)
  for k = 0, n - 1 do out[#out + 1] = i32(addr + 4 * k) end
end

local armed = false

-- Manette (comme les films).
local dest = nil
event.on_bus_exec(function() dest = reg(1) end, 0x02027F30, "PadIn")
event.on_bus_exec(function()
  if dest == nil then return end
  if armed then
    log:write("K;", emu.framecount(), ";", memory.read_u16_le(dest + 4, BUS), "\n")
  end
  dest = nil
end, 0x02028068, "PadOut")

-- Notre Robo à l'entrée d'UpdateRobo (format de fall_film.lua, plus S + 4 et S + 0x22).
event.on_bus_exec(function()
  if not armed or reg(0) ~= S then return end
  log:write(table.concat({ "X", emu.framecount(), S, reg(3), vec(S + 0x70), vec(S + 0x7C),
    vec(S + 0x94), i32(S + 0x68), memory.read_u8(S + 1, BUS), i32(S + 0x48),
    memory.read_s16_le(S + 0x24, BUS), memory.read_s8(S + 4, BUS),
    memory.read_s16_le(S + 0x22, BUS) }, ";"), "\n")
end, 0x020F5050, "RoboIn")

-- Caméras (comme les films).
local current = nil
event.on_bus_exec(function()
  if not armed then return end
  local cam, mode, obj, a = reg(0), reg(1), reg(2), reg(3)
  local base = u32(obj)
  log:write(table.concat({ "C", emu.framecount(), cam, mode,
    memory.read_u16_le(base + 0x168, BUS), memory.read_u16_le(base + 0x16A, BUS),
    robo(a), robo(u32(reg(13))), words(cam) }, ";"), "\n")
  current = cam
end, 0x020E8FB4, "CameraIn")
event.on_bus_exec(function()
  if current == nil then return end
  log:write(table.concat({ "D", emu.framecount(), current, words(current) }, ";"), "\n")
  current = nil
end, 0x020E959C, "CameraOut")

-- Notre pistolet, à l'entrée et à la sortie d'UpdateGun (format de gun_trace.lua).
local start = nil
local function gun_line(tag)
  local out = { tag, emu.framecount(), i32(RAND) }
  append_words(out, GUN, 16)
  append_words(out, start, 3)
  append_words(out, u32(GUN + 0x2118) + 4, 3)
  append_words(out, u32(GUN + 0x2114) + 4, 3)
  for slot = 0, 9 do append_words(out, GUN + 0x134 + 0x330 * slot, 12) end
  log:write(table.concat(out, ";"), "\n")
end
local inside = false
event.on_bus_exec(function()
  if not armed or reg(0) ~= GUN then return end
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
  if not armed or reg(0) ~= GUN then return end
  log:write(table.concat({ "T", emu.framecount(), s32(reg(1)), s32(reg(2)), s32(reg(3)),
    string.format("%08X", reg(14)) }, ";"), "\n")
end, 0x020FC0D4, "GunStart")

-- Les écrivains du sous-état (mot S + 4) et du compte à rebours (mot S + 0x24) : 2 guets.
local seen = {}
for _, offset in ipairs({ 0x04, 0x24 }) do
  event.on_bus_write(function()
    if not armed then return end
    local key = string.format("%d;%X;%X", emu.framecount(), offset, reg(15))
    if seen[key] then return end
    seen[key] = true
    log:write(table.concat({ "R", emu.framecount(), string.format("%02X", offset),
      string.format("%08X", reg(15)), string.format("%08X", reg(14)) }, ";"), "\n")
  end, S + offset, "Robo" .. offset)
end

-- Attente du combat : la caméra passe en mode 1 puis en mode 4 (comme les films).
local mode, seen_one = nil, false
event.on_bus_exec(function()
  mode = reg(1)
  if mode == 1 then seen_one = true end
end, 0x020E8E64, "Modes")

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
if GUN_FILE then equip_gun(GUN_FILE) end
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
    emu.frameadvance()
  end
end
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
