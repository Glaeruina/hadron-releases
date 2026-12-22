-- Phase 8, sous-étape 3 (EXP-031, relevé 1) : où vit l'attaque chargée ? ROM USA.
-- Lancé par l'assistant. Calqué sur pod_probe.lua (EXP-030, relevé 1).
--
-- 1. LoadPerformFile (0x02096A20) : à chaque appel, on attend son retour (r0 = le tampon) ;
--    le premier tampon dont le nom court (+0x10) est "SP_07" est notre fiche body. On note
--    toutes les catégories demandées (lignes L) pour apprendre celle des corps.
-- 2. Des guets de lecture sur cette fiche, posés dès son chargement : 0x240, 0x248, et chaque
--    demi-mot de 0x270 à 0x2A2 (le bloc de l'attaque chargée, hadron charges). Chaque
--    instruction lectrice est notée une fois par case, avec r0 à r3.
-- 3. À chaque pas de notre Robo (entrée de 0x020F5050) : sous-état S + 4, état d'animation
--    S + 0x48, horloge S + 0x5C, nos positions et celles de l'adversaire (IA muette).
-- 4. Entrée d'AddHit (0x020F13A4) : appelant, r0, genre (r1), facteur et type ([sp + 4],
--    [sp + 8]), fiche du coup (8 mots, [r3]).
-- 5. Arène de test, Robos posés sur la rangée dégagée (nous en (−70, 15), l'adversaire en
--    (−30, 15)), avant chaque scène : X bref ; X tenu 40 images ; saut puis X bref. Captures.
--
-- Sortie : traces/charge_probe.log
--   L;image;catégorie;appelant                       appel de LoadPerformFile
--   F;adresse de la fiche;appelant                   notre fiche body trouvée
--   B;image;[S + 0x370]                              la fiche vue par le Robo (au départ)
--   R;décalage;pc;r14;image;r0;r1;r2;r3              première lecture d'une case par un pc
--   P;image;S+4;S+0x48;S+0x5C;x;y;z;x2;y2;z2         un pas de notre Robo
--   H;image;appelant;r0;genre;facteur;type;fiche du coup (8 mots)
--   #;repère;image
-- Captures : traces/charge_probe_<n>.png

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/charge_probe.log"
local BUS = "ARM9 System Bus"
local S = 0x021C0248
local S2 = 0x021C3D14

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function i32(a) return memory.read_s32_le(a, BUS) end
local function at(x, z) return { math.floor(x * 4096), 410, math.floor(z * 4096) } end

local armed = false
local sheet = nil

-- Le nom court d'un tampon de fiche (+0x10, 16 octets au plus, terminé par 0).
local function short_name(base)
  local chars = {}
  for k = 0, 15 do
    local c = memory.read_u8(base + 0x10 + k, BUS)
    if c == 0 then break end
    chars[#chars + 1] = string.char(c)
  end
  return table.concat(chars)
end

-- Les guets sur la fiche. Une case = un demi-mot : une lecture d'un demi-mot à 0x272 ne
-- passerait peut-être pas par un guet posé sur 0x270.
local seen = {}
local function watch(base, offset)
  event.on_bus_read(function()
    local key = string.format("%X;%08X", offset, reg(15))
    if seen[key] then return end
    seen[key] = true
    log:write(table.concat({ "R", string.format("%X", offset), hex(reg(15)), hex(reg(14)),
      emu.framecount(), hex(reg(0)), hex(reg(1)), hex(reg(2)), hex(reg(3)) }, ";"), "\n")
    log:flush()
  end, base + offset, "Body" .. string.format("%X", offset))
end
local function watch_sheet(base)
  watch(base, 0x240)
  watch(base, 0x248)
  for offset = 0x270, 0x2A2, 2 do watch(base, offset) end
end

-- LoadPerformFile : un guet de retour par adresse de retour (posé une fois).
local returns = {}
event.on_bus_exec(function()
  local caller = hex(reg(14))
  log:write("L;", emu.framecount(), ";", reg(0), ";", caller, "\n")
  local back = reg(14) & 0xFFFFFFFE
  if sheet or returns[back] then return end
  returns[back] = true
  event.on_bus_exec(function()
    if sheet then return end
    local buffer = reg(0)
    if short_name(buffer) ~= "SP_07" then return end
    sheet = buffer
    log:write("F;", hex(sheet), ";", caller, "\n")
    log:flush()
    watch_sheet(sheet)
  end, back, "Loaded" .. hex(back))
end, 0x02096A20, "LoadPerform")

-- Chaque pas : l'IA de l'adversaire muette ; notre Robo noté.
event.on_bus_exec(function()
  local s = reg(0)
  if s == S2 then
    memory.write_u16_le(S2 + 0x3ABC, 0, BUS)
    memory.write_u16_le(S2 + 0x3ABE, 0, BUS)
    memory.write_u16_le(S2 + 0x3AC0, 0, BUS)
    return
  end
  if s ~= S or not armed then return end
  log:write(table.concat({ "P", emu.framecount(), memory.read_s8(S + 4, BUS), i32(S + 0x48),
    i32(S + 0x5C), i32(S + 0x70), i32(S + 0x74), i32(S + 0x78), i32(S2 + 0x70), i32(S2 + 0x74),
    i32(S2 + 0x78) }, ";"), "\n")
end, 0x020F5050, "RoboIn")

event.on_bus_exec(function()
  if not armed then return end
  local out = { "H", emu.framecount(), hex(reg(14)), hex(reg(0)), reg(1) & 0xFFFF,
    i32(reg(13) + 4), i32(reg(13) + 8) }
  for k = 0, 7 do out[#out + 1] = i32(reg(3) + 4 * k) end
  log:write(table.concat(out, ";"), "\n")
end, 0x020F13A4, "AddHit")

local mode, seen_one = nil, false
event.on_bus_exec(function()
  mode = reg(1)
  if mode == 1 then seen_one = true end
end, 0x020E8E64, "Modes")

local shots = 0
local function play(name, keys, frames, shoot_every)
  log:write("#;", name, ";", emu.framecount(), "\n")
  for i = 1, frames do
    joypad.set(keys)
    emu.frameadvance()
    if shoot_every and i % shoot_every == 0 then
      shots = shots + 1
      client.screenshot("C:/hadron/traces/charge_probe_" .. shots .. ".png")
    end
  end
end

-- Les deux Robos remis sur la rangée dégagée.
local function place()
  for i, c in ipairs(at(-70, 15)) do memory.write_s32_le(S + 0x70 + 4 * (i - 1), c, BUS) end
  for i, c in ipairs(at(-30, 15)) do memory.write_s32_le(S2 + 0x70 + 4 * (i - 1), c, BUS) end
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
place()
for _ = 1, 30 do emu.frameadvance() end
log:write("B;", emu.framecount(), ";", hex(memory.read_u32_le(S + 0x370, BUS)), "\n")
armed = true

play("repos", {}, 10)
play("X bref", { X = true }, 2)
play("après X bref", {}, 240, 8)

place()
play("repos 2", {}, 30)
play("X tenu", { X = true }, 40, 8)
play("après X tenu", {}, 240, 16)

place()
play("repos 3", {}, 30)
play("saut", { A = true }, 2)
play("en l'air", {}, 16)
play("X en l'air", { X = true }, 2)
play("après X en l'air", {}, 240, 16)

log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
