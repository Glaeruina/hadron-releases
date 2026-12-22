-- Phase 8, sous-étape 2 (EXP-030, relevé 1) : où vit le pod ? Sans personne devant. ROM USA.
-- Lancé par l'assistant. Calqué sur bomb_probe.lua (EXP-028, relevé 1).
--
-- 1. LoadPerformFile (0x02096A20) avec r0 = 10 (catégorie pod) : notre fiche est la première
--    demandée ; le tampon est rendu dans r0 au retour (adresse de retour = r14 à l'entrée).
-- 2. Des guets de lecture sur la fiche en mémoire : chaque mot de 0x0A0 à 0x128 (les réglages
--    chiffrés) ; chaque instruction lectrice notée une fois par mot, avec r0 à r3.
-- 3. Arène de test, Robos posés sur la rangée dégagée (nous en (−70, 15), l'adversaire muet en
--    (−30, 15)) ; L bref, puis L tenu 30 images et relâché, puis L bref encore ; captures.
-- 4. Notre sous-état S + 4 et notre état d'animation S + 0x48 quand ils changent.
-- 5. Les appels de 0x020F20A0 (le pod ? appelé après UpdateBomb) : r0 à r3 quand ils changent.
--
-- Sortie : traces/pod_probe.log
--   F;adresse de la fiche;appelant
--   R;décalage dans la fiche;pc;r14;image;r0;r1;r2;r3
--   S;image;S+4;S+0x48
--   U;image;r0;r1;r2;r3;r14
--   #;repère;image
-- Captures : traces/pod_probe_<n>.png

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/pod_probe.log"
local BUS = "ARM9 System Bus"
local S = 0x021C0248
local S2 = 0x021C3D14

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function at(x, z) return { math.floor(x * 4096), 410, math.floor(z * 4096) } end

local armed = false
local sheet = nil
local return_hook = nil

-- Les guets sur la fiche, posés dès que son adresse est connue.
local seen = {}
local function watch_sheet(base)
  for offset = 0x0A0, 0x128, 4 do
    event.on_bus_read(function()
      local key = string.format("%X;%08X", offset, reg(15))
      if seen[key] then return end
      seen[key] = true
      log:write(table.concat({ "R", string.format("%X", offset), hex(reg(15)), hex(reg(14)),
        emu.framecount(), hex(reg(0)), hex(reg(1)), hex(reg(2)), hex(reg(3)) }, ";"), "\n")
      log:flush()
    end, base + offset, "Pod" .. string.format("%X", offset))
  end
end

event.on_bus_exec(function()
  if sheet or reg(0) ~= 10 or return_hook then return end
  local back = reg(14) & 0xFFFFFFFE
  local caller = hex(reg(14))
  return_hook = event.on_bus_exec(function()
    if sheet then return end
    sheet = reg(0)
    log:write("F;", hex(sheet), ";", caller, "\n")
    log:flush()
    watch_sheet(sheet)
  end, back, "PodLoaded")
end, 0x02096A20, "LoadPerform")

-- L'IA de l'adversaire muette ; notre sous-état et notre état quand ils changent.
local last = nil
event.on_bus_exec(function()
  local s = reg(0)
  if s == S2 then
    memory.write_u16_le(S2 + 0x3ABC, 0, BUS)
    memory.write_u16_le(S2 + 0x3ABE, 0, BUS)
    memory.write_u16_le(S2 + 0x3AC0, 0, BUS)
    return
  end
  if s ~= S or not armed then return end
  local now = memory.read_s8(S + 4, BUS) .. ";" .. memory.read_s32_le(S + 0x48, BUS)
  if now ~= last then
    log:write("S;", emu.framecount(), ";", now, "\n")
    last = now
  end
end, 0x020F5050, "RoboIn")

-- Les appels de 0x020F20A0, notés quand leurs arguments changent.
local last_call = {}
event.on_bus_exec(function()
  if not armed then return end
  local r0 = reg(0)
  local args = table.concat({ hex(r0), hex(reg(1)), hex(reg(2)), hex(reg(3)), hex(reg(14)) }, ";")
  if last_call[r0] ~= args then
    log:write("U;", emu.framecount(), ";", args, "\n")
    last_call[r0] = args
  end
end, 0x020F20A0, "PodUpdate")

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
      client.screenshot("C:/hadron/traces/pod_probe_" .. shots .. ".png")
    end
  end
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
for i, c in ipairs(at(-70, 15)) do memory.write_s32_le(S + 0x70 + 4 * (i - 1), c, BUS) end
for i, c in ipairs(at(-30, 15)) do memory.write_s32_le(S2 + 0x70 + 4 * (i - 1), c, BUS) end
for _ = 1, 30 do emu.frameadvance() end
armed = true
play("repos", {}, 10)
play("L bref", { L = true }, 2)
play("après L bref", {}, 180, 15)
play("L tenu", { L = true }, 30, 10)
play("après L relâché", {}, 180, 15)
play("L bref 2", { L = true }, 2)
play("après L bref 2", {}, 180, 30)
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
