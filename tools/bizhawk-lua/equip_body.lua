-- Phase 8, sous-étape 1, pas 4 : équiper un autre corps dans l'arène de test, en écrivant son
-- nom dans la table des noms de pièces. Sans personne devant. ROM USA. Lancé par l'assistant.
--
-- Comment le jeu choisit le corps (code lu, loadout_*.lua) : 0x020443C8(catégorie 5, 3) prend
-- la première pièce dont les drapeaux ont les bits 0b11 (« possédée et équipée »
-- [HYPOTHÈSE]), et demande son nom à 0x02097160 ; pour la sauvegarde combat-depart.State,
-- c'est la case 0x020BFBCC ("SP_07"). Ce nom est recopié jusqu'au chargeur 0x02096A20.
-- Réécrire cette case (8 octets : 7 lettres au plus et un 0) fait charger un autre corps
-- (loadout_poke.lua). L'adversaire (fichier try001) n'est pas touché.
--
-- Utilisable seul (BODY_OVERRIDE, sinon "LR_01") : R, 150 images, capture, fichiers chargés.
-- Les autres relevés font `dofile` de ce fichier avec EQUIP_ONLY = true pour n'avoir que la
-- fonction `equip_body(nom)` (à appeler juste après `savestate.load`).
--
-- Sortie (seul) : traces/equip_<corps>.log (L;image;catégorie ou « fichier »;chemin) et
-- traces/equip_<corps>.png.

local BUS = "ARM9 System Bus"
local EQUIPPED_BODY_NAME = 0x020BFBCC

function equip_body(name)
  assert(#name <= 7, "nom de corps trop long : " .. name)
  for i = 0, 7 do
    local c = (i < #name) and string.byte(name, i + 1) or 0
    memory.write_u8(EQUIPPED_BODY_NAME + i, c, BUS)
  end
end

if EQUIP_ONLY then return end

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local BODY = BODY_OVERRIDE or "LR_01"
local OUT = "C:/hadron/traces/equip_" .. BODY .. ".log"

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function read_text(addr)
  local chars = {}
  for i = 0, 95 do
    local c = memory.read_u8(addr + i, BUS)
    if c == 0 then break end
    chars[#chars + 1] = string.char(c)
  end
  return table.concat(chars)
end

event.on_bus_exec(function()
  log:write("L;", emu.framecount(), ";", reg(0), ";", read_text(reg(1)), "\n")
end, 0x02096A20, "LoadPerform")
event.on_bus_exec(function()
  local path = read_text(reg(0))
  if path:find("body_") then log:write("L;", emu.framecount(), ";fichier;", path, "\n") end
end, 0x0203F4FC, "Load")

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
equip_body(BODY)
joypad.set({ R = true })
emu.frameadvance()
joypad.set({ R = true })
emu.frameadvance()
for _ = 1, 150 do emu.frameadvance() end
client.screenshot("C:/hadron/traces/equip_" .. BODY .. ".png")
log:close()
client.exit()
