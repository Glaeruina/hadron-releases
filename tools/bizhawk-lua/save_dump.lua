-- Phase 11, étape 11.2, partie a : la sauvegarde, telle que la puce la garde et telle que le jeu
-- l'a lue. ROM USA. Lancé par l'assistant, depuis la sauvegarde d'état de la carte (--load-state),
-- avant toute image.
--
-- Image : deux photos de la même chose. La puce de sauvegarde entière (zone « SRAM » de BizHawk),
-- et les blocs que le jeu en a tirés au démarrage, rangés en mémoire. Notre lecteur
-- (hadron_formats::save) doit rendre, depuis la première, exactement la seconde.
--
-- Sortie (<HADRON_OUT>, dossier existant) :
--   sram.bin     la puce entière (64 Kio attendus)
--   system.bin   [0x020C9208], 0x34 octets (bloc système, SaveSystemBlockGet)
--   game.bin     [0x020CB4E8], 0x56B8 octets (bloc de partie, SaveGameBlockGet)
--   e600.bin     [0x020CA814], 0xCD4 octets (bloc E600, SaveBlockE600Get)
--   save_dump.log  #;image;taille de la puce
-- Lancement :
--   HADRON_OUT=C:/hadron/traces/save/
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--load-state=C:/Emulators/BizHawk/NDS/State/explo-map.State"
--   "--lua=C:/hadron/tools/bizhawk-lua/save_dump.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")

local function dump(path, addr, len, zone)
  local f = assert(io.open(DIR .. path, "wb"))
  local bytes = {}
  for k = 0, len - 1 do bytes[#bytes + 1] = string.char(memory.read_u8(addr + k, zone)) end
  f:write(table.concat(bytes))
  f:close()
end

local sram = memory.getmemorydomainsize("SRAM")
dump("sram.bin", 0, sram, "SRAM")
dump("system.bin", 0x020C9208, 0x34, BUS)
dump("game.bin", 0x020CB4E8, 0x56B8, BUS)
dump("e600.bin", 0x020CA814, 0xCD4, BUS)
local log = assert(io.open(DIR .. "save_dump.log", "w"))
log:write(string.format("#;%d;%d\n", emu.framecount(), sram))
log:close()
client.exit()
