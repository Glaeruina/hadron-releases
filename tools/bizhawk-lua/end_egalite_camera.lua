-- EXP-041, relevé 12, partie « caméra » : end_camera.lua sur l'égalité (nos PV et ceux de
-- l'adversaire écrits à 0 dans la même image). Lancé par l'assistant.
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/end_egalite_camera.lua" "C:/hadron/rom/cra-usa.nds"
CAMERA_LOG = "C:/hadron/traces/end_egalite/end_camera.log"
CAMERA_SCENES = { { name = "egalite", foe_hp = 0, our_hp = 0, mute = true } }
CAMERA_FILM = "../end_egalite/end_camera_film.log"
dofile("C:/hadron/tools/bizhawk-lua/end_camera.lua")
