-- Phase 7, sous-étape 3, palier 3 (EXP-021, relevé 1) : qui repousse deux Robos qui se
-- touchent ? ROM USA.
--
-- Image : les collisions d'EXP-018 ne connaissent que le décor ; pourtant deux Robos qui se
-- touchent se repoussent (EXP-019, relevé 14). On cherche le code qui le fait, en posant des
-- guets d'écriture sur les deux positions (S + 0x70.., S₂ + 0x70..) : les écrivains déjà
-- connus (déplacement, glissement, sol) apparaissent, le nouveau sera la poussée.
--
-- Scène : nous en (−40, 30), l'adversaire 12 plus loin en +x, **tenu en place** (sa position
-- est réécrite après chaque image : sinon son IA s'enfuit, premier essai) ; Droite tenue.
-- Guets aussi sur notre élan (S + 0x7C..), si la poussée passe par lui.
--
-- Sortie : traces/push_probe.log (décimaux signés, adresses en hexadécimal)
--   W;image;qui (1 = nous, 2 = l'adversaire);décalage (0, 4, 8);valeur;r15;r14
--   V;image;décalage;valeur;r15;r14                         écriture de notre élan
--   Q;image;appelant;monde;A;B;pour A puis B : position (3);centre [S + 0x308] (3);
--     rayon [[S + 0x370] + 0x238];s8 S+4;s8 S+9;S+0x32C     entrée de PushRobos
--   q;image;position de A (3);position de B (3)             sortie de PushRobos
--   Y;image;qui;état S+0x48;S+4;position (3);élan (3)       entrée d'UpdateRobo
--   P;image;qui;position (3)                                 placement
--   #;repère;image
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --fullscreen --lua=...\push_probe.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/push_probe.log"
local BUS = "ARM9 System Bus"
local S = 0x021C0248
local S2 = 0x021C3D14

local function at(x, z) return { math.floor(x * 4096), 410, math.floor(z * 4096) } end
local R = { Right = true }
-- { repère, touches, images, notre placement, placement de l'adversaire }
local HELD = at(-28, 30)
local SEQUENCE = {
  { "placement", {}, 20, at(-40, 30), HELD },
  { "marche", R, 50 }, { "repos", {}, 30 },
}

local log = assert(io.open(OUT, "w"))
local armed = false
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function i32(addr) return s32(memory.read_u32_le(addr, BUS)) end
local function vec(addr) return table.concat({ i32(addr), i32(addr + 4), i32(addr + 8) }, ";") end

for who, base in ipairs({ S, S2 }) do
  for i = 0, 8, 4 do
    event.on_bus_write(function(_, value)
      if not armed then return end
      log:write(string.format("W;%d;%d;%d;%d;%08X;%08X\n", emu.framecount(), who, i,
        s32(value or 0), reg(15), reg(14)))
    end, base + 0x70 + i, "Pos" .. who .. "_" .. i)
  end
end

for i = 0, 8, 4 do
  event.on_bus_write(function(_, value)
    if not armed then return end
    log:write(string.format("V;%d;%d;%d;%08X;%08X\n", emu.framecount(), i, s32(value or 0),
      reg(15), reg(14)))
  end, S + 0x7C + i, "Vel" .. i)
end

-- PushRobos (0x020F3F78, notre nom) : entrée et sortie (0x020F41C0, commune à tous les chemins).
local pushing = nil
local function robo_side(s)
  return table.concat({ vec(s + 0x70), vec(s + 0x308), i32(memory.read_u32_le(s + 0x370, BUS) + 0x238),
    memory.read_s8(s + 4, BUS), memory.read_s8(s + 9, BUS), i32(s + 0x32C) }, ";")
end
event.on_bus_exec(function()
  if not armed then return end
  local a, b = reg(1), reg(2)
  pushing = { a, b }
  log:write(table.concat({ "Q", emu.framecount(), string.format("%08X;%08X;%08X;%08X", reg(14),
    reg(0), a, b), robo_side(a), robo_side(b) }, ";"), "\n")
end, 0x020F3F78, "PushIn")
event.on_bus_exec(function()
  if pushing == nil then return end
  log:write(table.concat({ "q", emu.framecount(), vec(pushing[1] + 0x70), vec(pushing[2] + 0x70) },
    ";"), "\n")
  pushing = nil
end, 0x020F41C0, "PushOut")

event.on_bus_exec(function()
  if not armed then return end
  local s = reg(0)
  local who = (s == S and 1) or (s == S2 and 2) or nil
  if who == nil then return end
  log:write(table.concat({ "Y", emu.framecount(), who, i32(s + 0x48), memory.read_s8(s + 4, BUS),
    vec(s + 0x70), vec(s + 0x7C) }, ";"), "\n")
end, 0x020F5050, "RoboIn")

local mode, seen_one = nil, false
event.on_bus_exec(function()
  mode = reg(1)
  if mode == 1 then seen_one = true end
end, 0x020E8E64, "Modes")

local function place(s, who, p)
  -- Pas de guet pendant notre propre écriture.
  local was = armed
  armed = false
  for i, c in ipairs(p) do
    memory.write_s32_le(s + 0x70 + 4 * (i - 1), c, BUS)
  end
  armed = was
  log:write("P;", emu.framecount(), ";", who, ";", table.concat(p, ";"), "\n")
end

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
  if move[4] then place(S, 1, move[4]) end
  if move[5] then place(S2, 2, move[5]) end
  for _ = 1, move[3] do
    joypad.set(move[2])
    emu.frameadvance()
    -- L'adversaire tenu (sans ligne P à chaque image, sans guet).
    armed = false
    for i, c in ipairs(HELD) do
      memory.write_s32_le(S2 + 0x70 + 4 * (i - 1), c, BUS)
    end
    armed = true
  end
end
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
