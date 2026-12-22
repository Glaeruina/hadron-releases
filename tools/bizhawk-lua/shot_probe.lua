-- Phase 7, sous-étape 1 (EXP-019, relevé 1) : reconnaissance du tir au pistolet (Basic Gun).
-- Que se passe-t-il quand on appuie sur B ? Sans personne devant. ROM USA.
--
-- Image : on pose une sonnette sur chaque case de la fiche « gun » copiée en mémoire. Quand
-- une instruction du jeu lit une case (délai, cadence, dégâts…), la sonnette note qui a lu et
-- quand. Le code qui lit la fiche au moment du tir est le code du tir.
--
-- Départ : combat-depart.State (garage) ; R ouvre l'arène de test ; notre Robo est en
-- S = 0x021C0248. Parcours : B bref, repos ; B tenu, repos ; saut puis B en l'air, repos.
--
-- Sortie : traces/shot_probe.log
--   L;image;catégorie;nom;destination          chaque fiche perform chargée (LoadPerformFile)
--   F;image;adresse;nom                        fiche gun rendue par le chargement (0x020FDB64)
--   X;image;objet;état S+0x48;S+4;S+1;S+0x22;S+0x24;position(3);élan(3)   entrée d'UpdateRobo
--   G;image;fiche;décalage;instruction;r14     première lecture d'une case de fiche gun par
--                                               cette instruction à cette image
--   #;repère;image
-- Captures : traces/shot_probe_<image>.png juste après le premier appui.
-- Lancement (par l'assistant) :
--   EmuHawk.exe --fullscreen --lua=...\shot_probe.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/shot_probe.log"
local SHOTS = "C:/hadron/traces/shot_probe_"
local BUS = "ARM9 System Bus"

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function i32(addr) return s32(memory.read_u32_le(addr, BUS)) end
local function vec(addr) return table.concat({ i32(addr), i32(addr + 4), i32(addr + 8) }, ";") end
-- Chaîne terminée par un zéro (le nom de la fiche passé à LoadPerformFile).
local function cstring(addr)
  local out = {}
  for i = 0, 31 do
    local b = memory.read_u8(addr + i, BUS)
    if b == 0 then break end
    out[#out + 1] = string.char(b)
  end
  return table.concat(out)
end

local armed = false

-- 1. Les fiches chargées : LoadPerformFile(catégorie r0, nom r1, destination r2).
-- Relevé 1, premier essai : la destination vaut 0 ; la fonction réserve elle-même la place
-- et rend l'adresse (r0 au retour). L'appel de la fiche gun est en 0x020FDB60 : au retour
-- (0x020FDB64), r0 doit pointer sur la fiche, qui commence par son nom.
event.on_bus_exec(function()
  log:write(table.concat({ "L", emu.framecount(), reg(0), cstring(reg(1)),
    string.format("%08X", reg(2)) }, ";"), "\n")
end, 0x02096A20, "LoadPerform")
local guns = {}
event.on_bus_exec(function()
  local base = reg(0)
  log:write(table.concat({ "F", emu.framecount(), string.format("%08X", base),
    cstring(base) }, ";"), "\n")
  guns[#guns + 1] = base
end, 0x020FDB64, "GunLoaded")

-- 2. Les sonnettes sur notre fiche gun (la première chargée : SP_07, gun001), posées une fois
-- la fiche connue. Peu de sonnettes : chacune ralentit TOUTES les lectures de l'émulateur
-- (premier essai : 1 000 sonnettes, 2 images par seconde). Une par mot de 4 octets, sur les
-- notes affichées (0x20..0x27) et le bloc du tir au sol (0xAC..0x14F). Une ligne par
-- (case, instruction) et par image.
local seen = {}
local function watch_gun(base)
  local offsets = { 0x20, 0x24 }
  for offset = 0xAC, 0x14C, 4 do offsets[#offsets + 1] = offset end
  for _, offset in ipairs(offsets) do
    event.on_bus_read(function()
      if not armed then return end
      local pc, lr = reg(15), reg(14)
      local key = string.format("%d;%X;%X;%X", emu.framecount(), base, offset, pc)
      if seen[key] then return end
      seen[key] = true
      log:write(table.concat({ "G", emu.framecount(), string.format("%08X", base),
        string.format("%03X", offset), string.format("%08X", pc),
        string.format("%08X", lr) }, ";"), "\n")
    end, base + offset, "Gun" .. offset)
  end
end

-- 3. L'état de chaque Robo à l'entrée d'UpdateRobo (r0 = l'objet Robo S).
event.on_bus_exec(function()
  if not armed then return end
  local s = reg(0)
  log:write(table.concat({ "X", emu.framecount(), string.format("%08X", s), i32(s + 0x48),
    memory.read_u8(s + 4, BUS), memory.read_u8(s + 1, BUS),
    memory.read_s16_le(s + 0x22, BUS), memory.read_s16_le(s + 0x24, BUS),
    vec(s + 0x70), vec(s + 0x7C) }, ";"), "\n")
end, 0x020F5050, "RoboIn")

-- Attente du combat : la caméra passe en mode 1 puis en mode 4 (même méthode que les films).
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

log:write("#;fiches gun;", #guns, "\n")
if guns[1] then watch_gun(guns[1]) end
armed = true

local function hold(name, buttons, frames, shots)
  log:write("#;", name, ";", emu.framecount(), "\n")
  for i = 1, frames do
    joypad.set(buttons)
    emu.frameadvance()
    if shots and i % 4 == 0 then client.screenshot(SHOTS .. emu.framecount() .. ".png") end
  end
end

hold("repos", {}, 30)
hold("B bref", { B = true }, 2)
hold("après B bref", {}, 90, true)
hold("B tenu", { B = true }, 120)
hold("après B tenu", {}, 90)
hold("saut", { A = true }, 2)
hold("montée", {}, 8)
hold("B en l'air", { B = true }, 2)
hold("après B en l'air", {}, 120)
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
