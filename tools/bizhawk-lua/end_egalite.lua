-- EXP-041, relevé 12 : l'égalité (nos PV et ceux de l'adversaire écrits à 0 dans la même image),
-- relevée comme la victoire et la défaite de référence. Lancé par l'assistant.
--   EGALITE_PART = "timeline" (défaut) : end_timeline.lua → traces/end_egalite/end_timeline.log
--   EGALITE_PART = "panel" (end_egalite_panel.lua) : end_panel.lua → traces/end_egalite_panel/
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/end_egalite.lua" "C:/hadron/rom/cra-usa.nds"
local SCENE = { { name = "egalite", foe_hp = 0, our_hp = 0, mute = true } }
if EGALITE_PART == "panel" then
  PANEL_DIR = "C:/hadron/traces/end_egalite_panel/"
  PANEL_SCENES = SCENE
  PANEL_FILM = "../end_egalite_panel/end_egalite_panel_film.log"
  dofile("C:/hadron/tools/bizhawk-lua/end_panel.lua")
else
  TIMELINE_DIR = "C:/hadron/traces/end_egalite/"
  TIMELINE_SCENES = SCENE
  TIMELINE_FILM = "../end_egalite/end_egalite_film.log"
  dofile("C:/hadron/tools/bizhawk-lua/end_timeline.lua")
end
