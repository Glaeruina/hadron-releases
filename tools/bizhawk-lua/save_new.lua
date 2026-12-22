-- Phase 11, étape 11.2, partie b2 (EXP-066) : la partie neuve du jeu. ROM USA. Lancé par
-- L'assistant, sans sauvegarde d'état, la puce de sauvegarde de BizHawk remplacée le temps du relevé
-- par une puce vierge (« .SaveRAM.vide-bizhawk »), puis remise.
--
-- Image : on allume une console neuve. Au démarrage, le jeu ne trouve aucune sauvegarde et
-- fabrique une partie neuve en mémoire (SaveLoadAllOnBoot → SaveGameBlockInitNew) ; on la
-- photographie un peu après.
--
-- Sortie (<HADRON_OUT>, dossier existant) :
--   system.bin    [0x020C9208], 0x34 octets (bloc système)
--   game.bin      [0x020CB4E8], 0x56B8 octets (bloc de partie)
--   save_new.log  #;image de la photo;passages dans SaveGameBlockInitNew;image du premier
-- Lancement :
--   HADRON_OUT=C:/hadron/traces/save/new/
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/save_new.lua"
--   "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
-- SaveGameBlockInitNew : un seul guet, à l'entrée.
local INIT_NEW = 0x020415CC
-- La photo : 60 images après le premier passage (le démarrage a fini de lire la puce) ; au
-- plus tard à l'image 1 800.
local AFTER, LAST = 60, 1800

local calls, first = 0, nil
event.onmemoryexecute(function()
  calls = calls + 1
  if not first then first = emu.framecount() end
end, INIT_NEW, "init_new", BUS)

local function dump(path, addr, len)
  local f = assert(io.open(DIR .. path, "wb"))
  local bytes = {}
  for k = 0, len - 1 do bytes[#bytes + 1] = string.char(memory.read_u8(addr + k, BUS)) end
  f:write(table.concat(bytes))
  f:close()
end

while emu.framecount() < LAST and not (first and emu.framecount() >= first + AFTER) do
  emu.frameadvance()
end
dump("system.bin", 0x020C9208, 0x34)
dump("game.bin", 0x020CB4E8, 0x56B8)
local log = assert(io.open(DIR .. "save_new.log", "w"))
log:write(string.format("#;%d;%d;%s\n", emu.framecount(), calls, tostring(first)))
log:close()
client.exit()
