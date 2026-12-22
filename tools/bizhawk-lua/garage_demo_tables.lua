-- Phase 11, étape 11.3, Garage, G7 partie c (EXP-067) : ce que voit le Garage d'une démo, à son
-- entrée (GarageSceneRun, 0x020E9588, ov000). ROM USA. Lancé par l'assistant avec une configuration
-- de BizHawk à part (--config, dossier des sauvegardes à soi) depuis titre-grg1.State ou
-- titre-grg2.State, sans aucune touche ; le script ferme BizHawk après l'entrée.
--
-- Sortie (<HADRON_OUT>, dossier existant) :
--   tables.log   M;mode de jeu (0x020C9198)
--                P;les pointeurs posés par ModeOwnedPartsGet (0x020C94E0, 0x020C94E4,
--                  0x020CB700, 0x020CB704 ; hexa)
--   mode_tables.bin   0x020C9100 à 0x020C9600 (les tables des modes 5 à 9)
--   game_block.bin    le bloc de partie (0x020CB4E8, 0x56B8 octets)
--   mode_records.bin  les fiches des pièces du mode 9 (0x020C9F1C, 0x8F8 octets)

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")

local function dump(path, addr, len)
  local f = assert(io.open(DIR .. path, "wb"))
  local t = {}
  for k = 0, len - 1 do t[#t + 1] = string.char(memory.read_u8(addr + k, BUS)) end
  f:write(table.concat(t))
  f:close()
end

local done = false
event.on_bus_exec(function()
  if done or memory.read_u32_le(0x020E9588, BUS) ~= 0xE92D4FF0 then return end
  done = true
  local log = assert(io.open(DIR .. "tables.log", "w"))
  log:write("M;", memory.read_u32_le(0x020C9198, BUS), "\n")
  log:write(string.format("P;%X;%X;%X;%X\n", memory.read_u32_le(0x020C94E0, BUS),
    memory.read_u32_le(0x020C94E4, BUS), memory.read_u32_le(0x020CB700, BUS),
    memory.read_u32_le(0x020CB704, BUS)))
  log:close()
  dump("mode_tables.bin", 0x020C9100, 0x500)
  dump("game_block.bin", 0x020CB4E8, 0x56B8)
  -- Les fiches des pièces du mode 9 (ModePartRecordsGet : saleté ; 0x8F8 octets).
  dump("mode_records.bin", 0x020C9F1C, 0x8F8)
end, 0x020E9588, "GarageDemoTables")

for _ = 1, 400 do
  emu.frameadvance()
  if done then break end
end
client.exit()
