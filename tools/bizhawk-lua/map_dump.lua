-- Phase 11, étape 11.1, partie c2 (EXP-065) : l'état de départ de la carte, pour la simulation.
-- ROM USA. Lancé par l'assistant, depuis la même sauvegarde que map_film.lua (--load-state), avant
-- toute image : c'est l'état de départ du film.
--
-- Image : une photo du carnet entier du « directeur » de l'aventure (les 60 personnages, la
-- caméra, l'état) et du contexte de la carte, prise avant de jouer.
--
-- Sortie (<HADRON_OUT>, dossier existant) :
--   director.bin   [0x02167190], 0x1A910 octets (AdvDirector, AdvDirectorRun)
--   mapctx.bin     [0x021671F4], 0x300 octets (contexte de carte : +0 numéro, +0x14 bornes)
--   map_dump.log   #;image;directeur;contexte (adresses)
-- Lancement :
--   HADRON_OUT=C:/hadron/traces/map/film/
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--load-state=C:/Emulators/BizHawk/NDS/State/explo-map.State"
--   "--lua=C:/hadron/tools/bizhawk-lua/map_dump.lua" "C:/hadron/rom/cra-usa.nds"

-- EXP-072, 12.3 c1 : MAP_DUMP_LIBRARY = true → seulement la fonction MapDump(dossier), appelée
-- par maps_visit.lua à chaque arrivée (le dossier existe, terminé par « / »).

local BUS = "ARM9 System Bus"
local DIR

local function dump(path, addr, len)
  local f = assert(io.open(DIR .. path, "wb"))
  local bytes = {}
  -- Lecture en bloc (bien plus rapide), octet par octet si BizHawk ne la connaît pas.
  local ok, block = pcall(memory.read_bytes_as_array, addr, len, BUS)
  if ok and block and #block == len then
    for k = 1, len do bytes[k] = string.char(block[k]) end
  else
    for k = 0, len - 1 do bytes[#bytes + 1] = string.char(memory.read_u8(addr + k, BUS)) end
  end
  f:write(table.concat(bytes))
  f:close()
end

function MapDump(dir)
DIR = dir
local director = memory.read_u32_le(0x02167190, BUS)
local context = memory.read_u32_le(0x021671F4, BUS)
dump("director.bin", director, 0x1A910)
dump("mapctx.bin", context, 0x300)
local log = assert(io.open(DIR .. "map_dump.log", "w"))
log:write(string.format("#;%d;%08X;%08X\n", emu.framecount(), director, context))
-- Partie c4a : le nom du fichier chibi de chaque sprite chargé (D + 0xC0C8, cases de 0x1A0 ;
-- +0x24 = 1 chargé ; +0 pointeur vers le nom, dans le tas) : S;n°;nom
for n = 0, 59 do
  local s = director + 0xC0C8 + n * 0x1A0
  if memory.read_u8(s + 0x24, BUS) == 1 then
    local p = memory.read_u32_le(s, BUS)
    local t = {}
    for k = 0, 15 do
      local b = memory.read_u8(p + k, BUS)
      if b == 0 then break end
      t[#t + 1] = string.char(b)
    end
    log:write("S;", n, ";", table.concat(t), "\n")
    -- Partie c4b : ses tuiles en mémoire (compactées, décalages de couleur déjà faits :
    -- [+0x168] = jeu de caractères, +0x10 taille, +0x14 données) dans chibi_<n>.bin, et le
    -- registre des tuiles déjà décalées ([+0x1C], 0x80 octets, un bit par n° de tuile) : M;n°;hex
    local chars = memory.read_u32_le(s + 0x168, BUS)
    local size = memory.read_u32_le(chars + 0x10, BUS)
    dump(string.format("chibi_%d.bin", n), memory.read_u32_le(chars + 0x14, BUS), size)
    local mask = memory.read_u32_le(s + 0x1C, BUS)
    local hex = {}
    for k = 0, 0x7F do hex[#hex + 1] = string.format("%02X", memory.read_u8(mask + k, BUS)) end
    log:write(string.format("M;%d;%08X;%08X;%s\n", n, chars, mask, table.concat(hex)))
  end
end
log:close()
end

if MAP_DUMP_LIBRARY then return end
MapDump(assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente"))
client.exit()
