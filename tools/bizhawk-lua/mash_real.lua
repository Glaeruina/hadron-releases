-- Complément avant la Phase 8 (2026-11-17) : le martelage et les coups reçus en l'air, sur
-- notre Robo, en **vrai** combat. ROM USA.
--
-- Image : hurt_real.lua, mais notre Robo n'est plus une poupée. Couché (DOWN), il martèle
-- les boutons selon un motif qui change à chaque DOWN ; pendant un sursaut ou un relevé, il
-- appuie aussi (le jeu doit l'ignorer) ; debout et au sol, il saute de temps en temps, pour
-- être touché en l'air. On note chaque lecture de la manette (K) : le test la rejoue.
--
-- Les motifs avancent d'un cran à **chaque lecture** de la manette par le jeu (une par pas,
-- EXP-016), et non à chaque image : sinon la lecture, toutes les 2 images, verrait toujours
-- la même moitié du motif.
--   DOWN n° (S + 0x58) mod 4 : 0 = A, B, A, B…   (change à chaque lecture)
--                              1 = A, rien, A…    (le lâcher compte-t-il ? S + 0x16)
--                              2 = A tenu         (un seul changement)
--                              3 = A, A, B, B…    (change une lecture sur deux)
--   sursaut (9) et relevé (12) : A, B, rien, en boucle
--   état normal (0), au sol : A tenu 6 lectures, puis 18 lectures sans rien
--   état normal, en l'air : rien (pas d'airdash)
--
-- Sauvegarde : vrai-combat-deploye.State (60 images après la sortie du cube), arène stage001
-- (EXP-024, point 2). Adresses : nous en 0x021C0614, l'adversaire (TF_01_H) en 0x021C40E0,
-- objet combat en 0x021C9A3C.
--
-- Sortie : traces/mash_real.log
--   R, T, M, Z, H, F, G, W, P, E : comme hurt_real.lua
--   K;image;tenus;destination                              lecture de la manette (fin de tour)
--   #;repère;image
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --fullscreen --lua=...\mash_real.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/vrai-combat-deploye.State"
-- Réglages facultatifs (EXP-036, rattrapage, `mash_more.lua`) : MASH_OUT (nom du fichier dans
-- traces/), MASH_START_HP, MASH_MAX_FRAMES. Sans réglage : le relevé d'origine.
local OUT = "C:/hadron/traces/" .. (MASH_OUT or "mash_real.log")
local BUS = "ARM9 System Bus"
local S = 0x021C0614
local S2 = 0x021C40E0
local COMBAT = 0x021C9A3C
-- Plus de PV que hurt_real (600) : plus de coups, donc plus de DOWN avant le KO.
local START_HP = MASH_START_HP or 1000
local MAX_FRAMES = MASH_MAX_FRAMES or 24000
local NEAR = 20 * 4096
local FAR = 30 * 4096

local log = assert(io.open(OUT, "w"))
local armed = false
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function u32(addr) return memory.read_u32_le(addr, BUS) end
local function i32(addr) return s32(u32(addr)) end
local function s16(addr) return memory.read_s16_le(addr, BUS) end
local function vec(addr) return table.concat({ i32(addr), i32(addr + 4), i32(addr + 8) }, ";") end
local function append_words(out, addr, n)
  for k = 0, n - 1 do out[#out + 1] = i32(addr + 4 * k) end
end
local function who_of(s) return (s == S and 1) or (s == S2 and 2) or nil end

-- Les motifs (une case par lecture de la manette).
local A, B, NONE = { A = true }, { B = true }, {}
local MASH = {
  [0] = { A, B },
  [1] = { A, NONE },
  [2] = { A },
  [3] = { A, A, B, B },
}
local SHAKEN = { A, B, NONE }
local JUMP = {}
for i = 1, 24 do JUMP[i] = (i <= 6) and A or NONE end

-- Nombre de lectures de la manette depuis le début : le cran de chaque motif.
local reads = 0
-- Le motif en cours, et la lecture où il a commencé (chaque motif repart de sa 1re case).
local current, since = nil, 0

-- Manette (comme les films) : destination à l'entrée, masque des tenus (+4) à la sortie.
local dest = nil
event.on_bus_exec(function() dest = reg(1) end, 0x02027F30, "PadIn")
event.on_bus_exec(function()
  if dest == nil then return end
  if armed then
    log:write("K;", emu.framecount(), ";", memory.read_u16_le(dest + 4, BUS), ";", hex(dest), "\n")
  end
  dest = nil
  reads = reads + 1
end, 0x02028068, "PadOut")

-- Les deux Robos à l'entrée d'UpdateRobo (format de react_probe.lua), et la phase du combat.
local tuning_logged = {}
event.on_bus_exec(function()
  if not armed then return end
  local s = reg(0)
  local who = who_of(s)
  if who == nil then return end
  if who == 1 then log:write("G;", emu.framecount(), ";", i32(COMBAT + 0x34), "\n") end
  local out = { "R", emu.framecount(), who }
  for k = 0, 11 do out[#out + 1] = memory.read_u8(s + k, BUS) end
  for _, off in ipairs({ 0x18, 0x22, 0x24, 0x26, 0x28 }) do out[#out + 1] = s16(s + off) end
  out[#out + 1] = memory.read_u16_le(s + 0x2A, BUS)
  for _, off in ipairs({ 0x34, 0x48, 0x58, 0x5C, 0x60, 0x68 }) do out[#out + 1] = i32(s + off) end
  out[#out + 1] = vec(s + 0x70)
  out[#out + 1] = vec(s + 0x7C)
  out[#out + 1] = vec(s + 0x94)
  out[#out + 1] = vec(s + 0xAC)
  append_words(out, s + 0x104, 9)
  out[#out + 1] = memory.read_u16_le(s + 0x3430, BUS)
  out[#out + 1] = i32(s + 0x38)
  out[#out + 1] = vec(s + 0xB8)
  out[#out + 1] = vec(s + 0xA0)
  for _, off in ipairs({ 0x3C, 0x40, 0x44, 0x64, 0x324 }) do out[#out + 1] = i32(s + off) end
  out[#out + 1] = vec(s + 0xF4)
  out[#out + 1] = i32(s + 0x54)
  out[#out + 1] = memory.read_u16_le(s + 0x16, BUS)
  log:write(table.concat(out, ";"), "\n")
  if not tuning_logged[who] then
    tuning_logged[who] = true
    local t = { "T", who }
    append_words(t, s + 0x39F8, 13)
    log:write(table.concat(t, ";"), "\n")
  end
end, 0x020F5050, "RoboIn")

-- Avant d'ouvrir une boîte qui n'est pas vide (comme hurt_real.lua).
local body_logged = {}
local opened = {}
event.on_bus_exec(function()
  if not armed then return end
  local s = reg(9)
  local who = who_of(s)
  if who == nil then return end
  local sp, box, r7 = reg(13), reg(4), reg(7)
  if not body_logged[who] then
    body_logged[who] = true
    local out = { "F", who, hex(reg(10)) }
    append_words(out, reg(10) + 0x184, (0x200 - 0x184) // 4)
    log:write(table.concat(out, ";"), "\n")
  end
  opened[who] = true
  local out = { "M", emu.framecount(), who, i32(sp + 0x30), i32(u32(sp + 0x30C) + 0x34) }
  append_words(out, box, 12)
  out[#out + 1] = vec(sp + 0x13C)
  out[#out + 1] = hex(r7)
  out[#out + 1] = s16(r7)
  out[#out + 1] = s16(r7 + 0x3C)
  log:write(table.concat(out, ";"), "\n")
end, 0x020F8358, "BoxOpen")

-- Boîte traitée et vidée (comme hurt_real.lua).
event.on_bus_exec(function()
  if not armed then return end
  local s = reg(9)
  local who = who_of(s)
  if who == nil or not opened[who] then return end
  opened[who] = false
  local sp = reg(13)
  local out = { "Z", emu.framecount(), who, memory.read_u8(s + 1, BUS), memory.read_s8(s + 4, BUS),
    memory.read_s8(s + 7, BUS), memory.read_s8(s + 8, BUS), memory.read_s8(s + 9, BUS),
    s16(s + 0x22), s16(s + 0x24), s16(s + 0x28), i32(s + 0x34), vec(s + 0x7C), vec(sp + 0x148),
    i32(s + 0x58) }
  log:write(table.concat(out, ";"), "\n")
end, 0x020F8B40, "BoxDone")

-- Entrée d'AddHit (0x020F13A4).
event.on_bus_exec(function()
  if not armed then return end
  local sp = reg(13)
  local out = { "H", emu.framecount(), hex(reg(14)), hex(reg(0)), s32(reg(1)) }
  append_words(out, sp, 3)
  append_words(out, reg(2), 3)
  append_words(out, reg(3), 8)
  log:write(table.concat(out, ";"), "\n")
end, 0x020F13A4, "AddHit")

-- Le verdict rangé (0x020E8410) : la fin du relevé.
local verdict_at = nil
event.on_bus_exec(function()
  if not armed then return end
  log:write(table.concat({ "W", emu.framecount(), i32(reg(7) + 0xC4) }, ";"), "\n")
  verdict_at = emu.framecount()
end, 0x020E8410, "Result")

-- Comme hurt_real.lua : nous ramène à NEAR de l'adversaire s'il s'éloigne (ligne P).
local last_place = -1000
local function approach()
  if emu.framecount() - last_place < 120 then return end
  if memory.read_s8(S + 4, BUS) ~= 0 or memory.read_u8(S2 + 1, BUS) == 2 then return end
  local fx, fy, fz = i32(S2 + 0x70), i32(S2 + 0x74), i32(S2 + 0x78)
  local dx, dz = i32(S + 0x70) - fx, i32(S + 0x78) - fz
  if math.sqrt(dx * dx + dz * dz) <= FAR then return end
  local d = math.sqrt(fx * fx + fz * fz)
  local k = d > 0 and NEAR / d or 0
  local p = { math.floor(fx - fx * k), fy, math.floor(fz - fz * k) }
  for i, c in ipairs(p) do
    memory.write_s32_le(S + 0x70 + 4 * (i - 1), c, BUS)
  end
  log:write("P;", emu.framecount(), ";1;", table.concat(p, ";"), "\n")
  last_place = emu.framecount()
end

-- Le motif qui convient à notre état, et sa case pour la prochaine lecture.
local function keys()
  local state = memory.read_s8(S + 4, BUS)
  local pattern
  if state == 10 or state == 11 then
    pattern = MASH[i32(S + 0x58) % 4]
  elseif state == 9 or state == 12 then
    pattern = SHAKEN
  elseif state == 0 and memory.read_u8(S + 1, BUS) ~= 2 then
    pattern = JUMP
  elseif state == 0 and current == JUMP then
    -- En l'air au milieu d'un saut : on finit le motif (A tenu, puis rien), sans le relancer.
    pattern = JUMP
  else
    pattern = { NONE }
  end
  if pattern ~= current then
    current, since = pattern, reads
  end
  return pattern[(reads - since) % #pattern + 1]
end

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
memory.write_s32_le(S + 0x34, START_HP, BUS)
log:write("E;", emu.framecount(), ";", START_HP, "\n")
armed = true
log:write("#;début;", emu.framecount(), "\n")
local frames = 0
while frames < MAX_FRAMES and (verdict_at == nil or emu.framecount() < verdict_at + 30) do
  -- Après le KO (phase 6 et suivantes) : plus rien, comme le jeu qui vide les manettes.
  if verdict_at == nil and i32(COMBAT + 0x34) == 5 then
    joypad.set(keys())
  else
    joypad.set({})
  end
  emu.frameadvance()
  frames = frames + 1
  if verdict_at == nil and i32(COMBAT + 0x34) == 5 then approach() end
  if frames % 1200 == 0 then
    client.screenshot("C:/hadron/traces/mash_real_" .. emu.framecount() .. ".png")
  end
end
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
