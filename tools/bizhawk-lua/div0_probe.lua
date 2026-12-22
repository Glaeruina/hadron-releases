-- EXP-024, point 4 (intermède rattrapage L0) : que rendent les fonctions du jeu quand on
-- divise par 0 ? ROM USA.
--
-- Image : on glisse un 0 dans la calculatrice du jeu, au moment où il s'en sert, et on lit ce
-- qu'elle répond. Le jeu ne divise jamais par 0 dans nos relevés : on le force, sur quelques
-- appels seulement, puis on laisse tout reprendre.
--
-- - FX_Div (0x0206A01C, r0 = numérateur, r1 = diviseur) : sur 6 appels, numérateur remplacé
--   par ±12 345 (signe alterné) et diviseur par 0 (emu.setregister, relu) ; le résultat est
--   lu au retour de FX_GetDivResult (0x0206A02C), avec DIVCNT (bit 14 = division par 0).
-- - VEC_Normalize (0x0206A274, r0 = entrée, r1 = sortie) : sur 4 appels, l'entrée est mise
--   à zéro ; la sortie est lue avant le retour (0x0206A390), puis l'entrée remise.
--
-- Prédiction (GBATEK : DIV0 → quotient ±1, de signe opposé au numérateur ; formules
-- d'arithmetic.md) : FX_Div(a, 0) = 0, VEC_Normalize(0) = (0, 0, 0).
--
-- Sortie : traces/div0_probe.log
--   A;image;lr;numérateur d'origine;diviseur d'origine;r0 relu;r1 relu    entrée de FX_Div
--   a;image;résultat;DIVCNT                                               son résultat
--   N;image;lr;entrée d'origine(3)                                        entrée de VEC_Normalize
--   n;image;sortie(3);DIVCNT                                              sa sortie
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --fullscreen --lua=...\div0_probe.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/div0_probe.log"
local BUS = "ARM9 System Bus"
local DIVCNT = 0x04000280

local log = assert(io.open(OUT, "w"))
local armed = false
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end

local divs, pending_div = 0, false
event.on_bus_exec(function()
  if not armed or divs >= 6 then return end
  local numer, denom = s32(reg(0)), s32(reg(1))
  local forced = (divs % 2 == 0) and 12345 or -12345
  emu.setregister("ARM9 r0", forced & 0xFFFFFFFF)
  emu.setregister("ARM9 r1", 0)
  log:write(table.concat({ "A", emu.framecount(), hex(reg(14)), numer, denom, s32(reg(0)),
    s32(reg(1)) }, ";"), "\n")
  pending_div = true
end, 0x0206A01C, "DivIn")
event.on_bus_exec(function()
  if not pending_div then return end
  pending_div = false
  divs = divs + 1
  log:write(table.concat({ "a", emu.framecount(), s32(reg(0)),
    hex(memory.read_u16_le(DIVCNT, BUS)) }, ";"), "\n")
end, 0x0206A02C, "DivOut")

local norms, pending_norm = 0, nil
event.on_bus_exec(function()
  if not armed or norms >= 4 then return end
  local src = reg(0)
  local saved = {}
  for k = 0, 2 do
    saved[k + 1] = memory.read_u32_le(src + 4 * k, BUS)
    memory.write_u32_le(src + 4 * k, 0, BUS)
  end
  log:write(table.concat({ "N", emu.framecount(), hex(reg(14)), s32(saved[1]), s32(saved[2]),
    s32(saved[3]) }, ";"), "\n")
  pending_norm = { src = src, saved = saved }
end, 0x0206A274, "NormIn")
event.on_bus_exec(function()
  if pending_norm == nil then return end
  local dst = reg(1)
  local out = { "n", emu.framecount() }
  for k = 0, 2 do out[#out + 1] = s32(memory.read_u32_le(dst + 4 * k, BUS)) end
  out[#out + 1] = hex(memory.read_u16_le(DIVCNT, BUS))
  log:write(table.concat(out, ";"), "\n")
  -- L'entrée remise (si elle n'est pas aussi la sortie).
  if pending_norm.src ~= dst then
    for k = 0, 2 do memory.write_u32_le(pending_norm.src + 4 * k, pending_norm.saved[k + 1], BUS) end
  end
  pending_norm = nil
  norms = norms + 1
end, 0x0206A390, "NormOut")

-- Attente du combat (comme les films).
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
for _ = 1, 120 do
  joypad.set({ Right = true })
  emu.frameadvance()
end
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
