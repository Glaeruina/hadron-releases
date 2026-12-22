-- Phase 5, EXP-017 (relevé 15) : la marche au sol branchée de bout en bout. Le test Rust ne
-- reçoit que les lectures de la manette et la position de l'adversaire ; il doit retrouver,
-- pas après pas, la position de notre Robo. Sans personne devant. ROM USA.
--
-- Départ : combat-depart.State (menu du garage) ; R ouvre l'arène de test. Marche seulement
-- (pas de saut), en allers-retours pour rester loin des murs (collisions : Phase 6).
--
-- Sortie : traces/walk_trace.log (décimaux signés) :
--   K;image;tenues                                   lecture de la manette du combat
--   P;image                                          début d'un pas (CombatTick)
--   X;image;S;cam;position(3);élan(3);direction(3);vitesse;drapeau S+1;S+0x3C;S+0x40;
--     S+0x44;S+0x64;poussée S+0xA0(3);sol S+0xB8(3);vitesse max S+0x39F8;
--     accélération S+0x3A00;virage max S+0x3A04;seuil u16 [[sp]+8];état S+0x48;
--     reprise s16 S+0x24;total s16 S+0x22;supplément s16 S+0x26;intensité S+0x38;
--     airdashes s8 S+3;s8 S+4;s8 S+5
--                                                    entrée d'UpdateRobo, notre Robo
--   W;image;croix;angle caméra                       entrée de WishDirectionFromPad, notre Robo
--   C;image;cam;mode;borne1;borne2;A(4);B(4);38 mots  entrée d'UpdateCamera (toutes)
--   D;image;cam;38 mots                              sortie d'UpdateCamera
--
-- Lancement (par l'assistant) :
--   EmuHawk.exe --fullscreen --lua=...\walk_trace.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
-- jump_trace.lua remplace OUT et SEQUENCE (globales posées avant dofile).
local OUT = OUT_OVERRIDE or "C:/hadron/traces/walk_trace.log"
local BUS = "ARM9 System Bus"

local U, D, L, R = { Up = true }, { Down = true }, { Left = true }, { Right = true }
local UR, UL = { Up = true, Right = true }, { Up = true, Left = true }
local DR, DL = { Down = true, Right = true }, { Down = true, Left = true }
-- Le Robo part de (−60, 0), entre le mur (x = −76) et un muret (x ∈ [−52, −48]) percé d'une
-- ouverture autour de z = 0 ; derrière, une zone libre d'environ x ∈ [−44, −12], z ∈ [−24, 24]
-- (géométrie de stage001_HIT lue avec apicula ; le sens de l'axe z reste à vérifier).
-- SETUP amène le Robo vers (−29, 0) (bas-droite ≈ +x avec la caméra du départ) ; le repère
-- « début » n'est posé qu'ensuite : le test part de là. SEQUENCE reste à une dizaine d'unités.
-- Essais précédents : mur touché au 36ᵉ pas, puis murets touchés pendant des courses longues.
local SETUP = { { {}, 30 }, { DR, 36 }, { {}, 60 } }
-- Après SETUP, le Robo est vers (−25,6, −4,2) ; collisions relevées : boîte du centre à
-- x ≈ −11,2, muret à x ≈ −48 : rafales courtes (≤ 8 unités), chacune suivie de son contraire.
local SEQUENCE = SEQUENCE_OVERRIDE or {
  { U, 10 }, { D, 10 }, { R, 10 }, { L, 10 }, { UR, 10 }, { DL, 10 }, { UL, 10 }, { DR, 10 },
  { {}, 20 },
  { D, 4 }, { {}, 4 }, { D, 4 }, { {}, 4 }, { U, 8 }, { {}, 20 },
  { R, 10 }, { U, 10 }, { L, 10 }, { D, 10 }, { R, 10 }, { U, 10 }, { L, 10 }, { D, 10 },
  { {}, 20 },
  { DR, 16 }, { UL, 16 }, { DL, 16 }, { UR, 16 }, { {}, 30 },
  { U, 12 }, { D, 12 }, { L, 12 }, { R, 12 }, { {}, 20 },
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
local function read_name(addr)
  local chars = {}
  for i = 0, 15 do
    local c = memory.read_u8(addr + i, BUS)
    if c == 0 then break end
    chars[#chars + 1] = string.char(c)
  end
  return table.concat(chars)
end

local S = nil
event.on_bus_exec(function()
  local s = reg(0)
  if S == nil and read_name(u32(s + 0x304 + 0x6C)) == "SP_07_H" then S = s end
end, 0x020F4328, "FindRobo")

local dest = nil
event.on_bus_exec(function() dest = reg(1) end, 0x02027F30, "PadIn")
event.on_bus_exec(function()
  if dest == nil then return end
  log:write("K;", emu.framecount(), ";", memory.read_u16_le(dest + 4, BUS), "\n")
  dest = nil
end, 0x02028068, "PadOut")
event.on_bus_exec(function() log:write("P;", emu.framecount(), "\n") end, 0x020E9638, "Step")

event.on_bus_exec(function()
  if S == nil or reg(0) ~= S then return end
  local arg = u32(reg(13))
  log:write(table.concat({ "X", emu.framecount(), S, reg(3), vec(S + 0x70), vec(S + 0x7C),
    vec(S + 0x94), i32(S + 0x68), memory.read_u8(S + 1, BUS), i32(S + 0x3C), i32(S + 0x40),
    i32(S + 0x44), i32(S + 0x64), vec(S + 0xA0), vec(S + 0xB8), i32(S + 0x39F8),
    i32(S + 0x3A00), memory.read_s16_le(S + 0x3A04, BUS), memory.read_u16_le(arg + 8, BUS),
    i32(S + 0x48), memory.read_s16_le(S + 0x24, BUS), memory.read_s16_le(S + 0x22, BUS),
    memory.read_s16_le(S + 0x26, BUS), i32(S + 0x38), memory.read_s8(S + 3, BUS),
    memory.read_s8(S + 4, BUS), memory.read_s8(S + 5, BUS),
    -- Relevé 16 : contrôle en l'air (accélération S+0x3A10, vitesse max u16 S+0x3A0E).
    i32(S + 0x3A10), memory.read_u16_le(S + 0x3A0E, BUS),
    -- Relevé 17 : airdash (prépa s16 S+0x3A18, supplément s16 S+0x3A1A, pas d'élan u16
    -- S+0x3A20, vitesse S+0x3A24, nombre s16 S+0x3A28, compteur d'élan u16 S+0x18,
    -- orientation S+0xC4).
    memory.read_s16_le(S + 0x3A18, BUS), memory.read_s16_le(S + 0x3A1A, BUS),
    memory.read_u16_le(S + 0x3A20, BUS), i32(S + 0x3A24), memory.read_s16_le(S + 0x3A28, BUS),
    memory.read_u16_le(S + 0x18, BUS), vec(S + 0xC4) },
    ";"), "\n")
end, 0x020F5050, "RoboIn")

event.on_bus_exec(function()
  if S == nil or reg(0) ~= S then return end
  log:write("W;", emu.framecount(), ";", memory.read_u16_le(S + 0x3AC0, BUS), ";",
    memory.read_u16_le(reg(1) + 0x72, BUS), "\n")
end, 0x020F4F8C, "WishIn")

local current = nil
event.on_bus_exec(function()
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

-- Relevé 16 : qui écrit l'élan de notre Robo (S + 0x7C), lu à l'entrée des fonctions
-- (l'appelant r14 y est fiable) :
--   M;image;fonction;appelant;f;a(3);b(3)     VEC_MultAdd (0x0206A0C0) : sortie r3, b + f·a
--   M;image;fonction;appelant;-;a(3);b(3)     VEC_Add (0x0206A530) : sortie r2
--   M;image;fonction;appelant;f;a(3);-;-;-    VEC_Scale (0x02033804) : sortie r2, a × f
event.on_bus_exec(function()
  if S == nil or reg(3) ~= S + 0x7C then return end
  log:write(table.concat({ "M", emu.framecount(), "MultAdd", string.format("%08X", reg(14) - 4),
    s32(reg(0)), vec(reg(1)), vec(reg(2)) }, ";"), "\n")
end, 0x0206A0C0, "MultAddVel")
event.on_bus_exec(function()
  if S == nil or reg(2) ~= S + 0x7C then return end
  log:write(table.concat({ "M", emu.framecount(), "Add", string.format("%08X", reg(14) - 4), "-",
    vec(reg(0)), vec(reg(1)) }, ";"), "\n")
end, 0x0206A530, "AddVel")
event.on_bus_exec(function()
  if S == nil or reg(2) ~= S + 0x7C then return end
  log:write(table.concat({ "M", emu.framecount(), "Scale", string.format("%08X", reg(14) - 4),
    s32(reg(1)), vec(reg(0)), "-;-;-" }, ";"), "\n")
end, 0x02033804, "ScaleVel")
-- Relevé 16 : écritures directes de l'élan horizontal (x : S + 0x7C, z : S + 0x84).
--   V;image;composante;instruction (r15);r14;valeur
local velocity_watched = false
local function watch_velocity()
  for _, f in ipairs({ { 0x7C, "x" }, { 0x84, "z" } }) do
    event.on_bus_write(function(_, value)
      log:write(table.concat({ "V", emu.framecount(), f[2], string.format("%08X", reg(15)),
        string.format("%08X", reg(14)), s32(value or 0) }, ";"), "\n")
    end, S + f[1], "Vel" .. f[2])
  end
  velocity_watched = true
end
event.on_bus_exec(function()
  if S ~= nil and not velocity_watched then watch_velocity() end
end, 0x020E9638, "WatchVelocity")

-- Vrai combat (real_trace.lua) : autre sauvegarde, déjà dans l'arène ; ni R ni attente.
STATE = STATE_OVERRIDE or STATE
SETUP = SETUP_OVERRIDE or SETUP
assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
if not SKIP_LAUNCH then
  joypad.set({ R = true })
  emu.frameadvance()
  joypad.set({ R = true })
  emu.frameadvance()
  for _ = 1, 600 do emu.frameadvance() end
end
for _, move in ipairs(SETUP) do
  for _ = 1, move[2] do
    joypad.set(move[1])
    emu.frameadvance()
  end
end
log:write("#;début;", emu.framecount(), "\n")
for _, move in ipairs(SEQUENCE) do
  for _ = 1, move[2] do
    joypad.set(move[1])
    emu.frameadvance()
  end
end
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
