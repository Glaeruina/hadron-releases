-- Phase 8, sous-étape 2, pas 2 : équiper un autre pistolet dans l'arène de test, en écrivant
-- son nom de fichier dans la table des noms de pièces. Sans personne devant. ROM USA. Lancé par
-- L'assistant.
--
-- Comme pour le corps (equip_body.lua, EXP-025 relevé 1) : le jeu demande chaque fiche par
-- son nom à LoadPerformFile (0x02096A20) ; pour le pistolet (catégorie 8), c'est le nom du
-- fichier ("gun001", traces/equip_LR_01.log). Pour la sauvegarde combat-depart.State, la table
-- des noms (loadout_dump.log) n'en a qu'une copie : la case 0x020C03A4 [HYPOTHÈSE] (ce script
-- la vérifie).
--
-- Utilisable seul (GUN_OVERRIDE, sinon "gun002" = GU_3WAY, 3 balles par salve) : R, 150 images,
-- capture, B, 20 images, capture. Les autres relevés font `dofile` de ce fichier avec
-- EQUIP_ONLY = true pour n'avoir que `equip_gun(nom)` (à appeler juste après savestate.load).
--
-- Sortie (seul) : traces/equip_<pistolet>.log (L;image;catégorie;nom demandé, ou
-- L;image;fichier;chemin) et traces/equip_<pistolet>_{repos,tir}.png.

local BUS = "ARM9 System Bus"
local EQUIPPED_GUN_NAME = 0x020C03A4

function equip_gun(name)
  assert(#name <= 7, "nom de pistolet trop long : " .. name)
  for i = 0, 7 do
    local c = (i < #name) and string.byte(name, i + 1) or 0
    memory.write_u8(EQUIPPED_GUN_NAME + i, c, BUS)
  end
end

if EQUIP_ONLY then return end

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local GUN = GUN_OVERRIDE or "gun002"
local BASE = "C:/hadron/traces/equip_" .. GUN
local log = assert(io.open(BASE .. ".log", "w"))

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

-- Ce qui est lu avant l'écriture : la case doit contenir "gun001" (sinon l'adresse est fausse).
local function slot_text() return read_text(EQUIPPED_GUN_NAME) end

-- Les fiches demandées (toutes catégories), puis les fichiers des pistolets.
event.on_bus_exec(function()
  log:write("L;", emu.framecount(), ";", reg(0), ";", read_text(reg(1)), "\n")
end, 0x02096A20, "LoadPerform")
event.on_bus_exec(function()
  local path = read_text(reg(0))
  if path:find("gun_") then log:write("L;", emu.framecount(), ";fichier;", path, "\n") end
end, 0x0203F4FC, "Load")

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
log:write("C;avant;", slot_text(), "\n")
equip_gun(GUN)
log:write("C;après;", slot_text(), "\n")

joypad.set({ R = true })
emu.frameadvance()
joypad.set({ R = true })
emu.frameadvance()
for _ = 1, 150 do emu.frameadvance() end
client.screenshot(BASE .. "_repos.png")

-- B tenu deux images (comme les relevés du tir, EXP-019), puis 20 images pour voir les balles.
for _ = 1, 2 do
  joypad.set({ B = true })
  emu.frameadvance()
end
for _ = 1, 20 do emu.frameadvance() end
client.screenshot(BASE .. "_tir.png")

log:close()
client.exit()
