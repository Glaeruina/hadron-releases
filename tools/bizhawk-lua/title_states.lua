-- Phase 11, écran-titre, partie f-a (EXP-068) : deux sauvegardes d'état sur l'écran « appuie »,
-- juste avant les combats de démonstration, pour ne plus repartir de l'allumage. ROM USA. Lancé
-- par l'assistant avec une configuration de BizHawk à part (--config) : la sauvegarde du développeur
-- n'est jamais touchée.
--
-- Depuis l'allumage, sans toucher à rien (relevé demo_look, 2026-11-26) : le premier combat de
-- démonstration commence à l'image 1 303 (btl01), le second à 7 914 (btl02).
--   titre-demo1.State   image 1 200 (« appuie », 10 s d'attente en cours)
--   titre-demo2.State   image 7 850 (« appuie », après le film d'ouverture rejoué)
-- Garage, G7 (EXP-067) : les deux démos du Garage commencent à 4 857 (grg01) et 13 421 (grg02).
--   titre-grg1.State    image 4 800 (« appuie », après le combat 1 et le film d'ouverture)
--   titre-grg2.State    image 13 360 (« appuie », après le film n° 3 et le film d'ouverture)
-- Une sauvegarde déjà présente n'est pas réécrite.
-- Lancement (sans --load-state : l'allumage) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--config=<copie de config.ini>"
--   "--lua=C:/hadron/tools/bizhawk-lua/title_states.lua"
--   "C:/hadron/rom/cra-usa.nds"

local DIR = "C:/Emulators/BizHawk/NDS/State/"
local AT = { [1200] = "titre-demo1.State", [7850] = "titre-demo2.State",
  [4800] = "titre-grg1.State", [13360] = "titre-grg2.State" }
local LAST = 13360

local function exists(path)
  local f = io.open(path, "rb")
  if f then f:close() end
  return f ~= nil
end

local base = emu.framecount()
while emu.framecount() - base < LAST do
  emu.frameadvance()
  local name = AT[emu.framecount() - base]
  if name and not exists(DIR .. name) then
    savestate.save(DIR .. name)
    print("sauvegarde " .. name .. " à l'image " .. (emu.framecount() - base))
  end
end
client.exit()
