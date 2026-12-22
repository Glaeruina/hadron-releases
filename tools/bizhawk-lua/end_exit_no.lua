-- EXP-041, relevé 12, partie « No » : end_exit.lua sur la seule scène defaite_no (droite tenue
-- deux images). Lancé par l'assistant.
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/end_exit_no.lua" "C:/hadron/rom/cra-usa.nds"
EXIT_SCENES = { "defaite_no" }
EXIT_LOG = "end_exit_no.log"
EXIT_FILM = "../end_exit/end_exit_no_film.log"
dofile("C:/hadron/tools/bizhawk-lua/end_exit.lua")
