-- Phase 9, sous-étape 4 (EXP-040, fin du combat) : ce qui suit le KO, en victoire et en
-- défaite. ROM USA. Lancé par l'assistant. Aucun appel externe.
--
-- Image : on pousse un Robo à 0 PV en écrivant dans sa fiche, puis on regarde le jeu dérouler
-- la fin : gros « KO », fondu au blanc, verdict, puis l'écran de fin (estrade, résultats…),
-- avec une photo par seconde et la liste des fichiers que le jeu charge pour ces écrans.
--
-- Raccourci assumé : les PV sont écrits à 0 (le guetteur du KO, 0x020E6960, voit PV ≤ 0 après
-- le pas suivant et lance la phase 6 comme après un vrai coup) ; le perdant ne fait donc pas la
-- chute du coup de grâce (DOWN de 255 pas), seulement ce que le combat affiche ensuite. Le
-- relevé fidèle (coup reçu à 1 PV) viendra après.
--
-- Deux scènes, chacune depuis vrai-combat-deploye.State (vrai combat stage001 contre TF_01,
-- 60 images après la sortie du cube ; adresses d'EXP-023 / hurt_real.lua) :
--   victoire : PV de l'adversaire (S₂ + 0x34) écrits à 0 ;
--   defaite  : nos PV (S + 0x34) écrits à 0.
-- Ensuite SECONDS secondes : manette vide pendant QUIET secondes, puis A appuyé une image
-- toutes les 2 s (au cas où les écrans de fin attendent une touche).
--
-- Sortie : traces/end_probe/end_probe.log
--   #;scène;nom;image
--   L;image;appelant;chemin       fichier chargé (0x0203F4FC, comme hurt_real.lua)
--   F;image;phase                 changement de la phase du combat [combat + 0x34]
--   W;image;résultat              verdict rangé [r7 + 0xC4] (0x020E8410 : 2 victoire,
--                                 4 défaite, 5 égalité)
--   A;image                       A appuyé
--   S;image;fichier               capture (traces/end_probe/<scène>_<image>.png, 256 × 384)
-- Le dossier traces/end_probe/ doit exister (Lua n'en crée pas).
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/end_probe.lua" "C:/hadron/rom/cra-usa.nds"

local STATE = "C:/Emulators/BizHawk/NDS/State/vrai-combat-deploye.State"
local DIR = "C:/hadron/traces/end_probe/"
local BUS = "ARM9 System Bus"
local S = 0x021C0614
local S2 = 0x021C40E0
local COMBAT = 0x021C9A3C
local SECONDS = END_SECONDS or 60
local QUIET = 15
local SCENES = END_SCENES or { { "victoire", S2 }, { "defaite", S } }

local log = assert(io.open(DIR .. "end_probe.log", "w"))
local scene = nil
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function read_text(addr)
  local chars = {}
  for i = 0, 95 do
    local c = memory.read_u8(addr + i, BUS)
    if c == 0 then break end
    chars[#chars + 1] = string.char(c)
  end
  return table.concat(chars)
end

-- Les fichiers chargés (même fonction que hurt_real.lua, temps 1).
event.on_bus_exec(function()
  if scene == nil then return end
  log:write("L;", emu.framecount(), ";", hex(reg(14)), ";", read_text(reg(0)), "\n")
end, 0x0203F4FC, "Load")

-- Le verdict rangé.
event.on_bus_exec(function()
  if scene == nil then return end
  log:write("W;", emu.framecount(), ";", memory.read_s32_le(reg(7) + 0xC4, BUS), "\n")
end, 0x020E8410, "Result")

for _, s in ipairs(SCENES) do
  local name, who = s[1], s[2]
  assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
  scene = name
  log:write("#;scène;", name, ";", emu.framecount(), "\n")
  memory.write_s32_le(who + 0x34, 0, BUS)
  local start = emu.framecount()
  local phase = nil
  local frames = 0
  while frames < SECONDS * 60 do
    local press = frames >= QUIET * 60 and frames % 120 == 0
    joypad.set(press and { A = true } or {})
    if press then log:write("A;", emu.framecount(), "\n") end
    emu.frameadvance()
    frames = frames + 1
    -- La phase (lue seulement tant que l'objet combat semble en place : valeurs 0 à 15).
    local p = memory.read_s32_le(COMBAT + 0x34, BUS)
    if p ~= phase then
      log:write("F;", emu.framecount(), ";", p, "\n")
      phase = p
    end
    if frames % 60 == 0 then
      local file = DIR .. name .. "_" .. emu.framecount() .. ".png"
      client.screenshot(file)
      log:write("S;", emu.framecount(), ";", file, "\n")
    end
  end
  log:write("#;fin;", name, ";", emu.framecount() - start, "\n")
end
scene = nil
log:close()
client.exit()
