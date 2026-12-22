-- Phase 12, étape 12.2 c1 (EXP-071) : un film de la carte avec toutes les pièces propres (la
-- branche « propre » de PartDirt, la scène de girlb). ROM USA. Lancé par l'assistant.
--
-- Image : avant la première image, on passe un chiffon magique sur toutes les pièces : chaque
-- niveau de saleté au-dessus de 1 est ramené à 1 dans la table des fiches de pièces du mode
-- histoire (ModePartRecordsGet : bloc de partie 0x020CB4E8 + 0x220). Seuls les niveaux sont
-- touchés (ceux que lit PartDirtScore) ; les compteurs et l'octet d'ensemble restent.
--
-- Variables : celles du script qui suit, HADRON_CLEAN_NEXT (npc_film.lua par défaut). Sortie : les siennes, plus
-- <HADRON_OUT>clean.log : une ligne « D;famille;ligne;niveau n°;avant » par niveau ramené.

local BUS = "ARM9 System Bus"
local TABLE = 0x020CB4E8 + 0x220
-- Famille, début dans la table, taille d'une case, nombre de niveaux, place des niveaux, lignes
-- du catalogue (PartFamily::dirt_layout, PartCatalogCount).
local FAMILIES = {
  { "corps", 0x000, 0x18, 7, 0x10, 58 },
  { "gun", 0x570, 4, 1, 2, 63 },
  { "bombe", 0x66C, 4, 1, 2, 53 },
  { "pod", 0x740, 4, 1, 2, 56 },
  { "jambes", 0x820, 8, 2, 4, 27 },
}

local out_dir = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local log = assert(io.open(out_dir .. "clean.log", "w"))
for _, f in ipairs(FAMILIES) do
  local name, start, size, count, levels, lines = f[1], f[2], f[3], f[4], f[5], f[6]
  for line = 0, lines - 1 do
    for k = 0, count - 1 do
      local at = TABLE + start + size * line + levels + k
      local level = memory.read_s8(at, BUS)
      if level > 1 then
        log:write("D;", name, ";", line, ";", k, ";", level, "\n")
        memory.write_s8(at, 1, BUS)
      end
    end
  end
end
log:close()

dofile("C:/hadron/tools/bizhawk-lua/" .. (os.getenv("HADRON_CLEAN_NEXT") or "npc_film.lua"))
