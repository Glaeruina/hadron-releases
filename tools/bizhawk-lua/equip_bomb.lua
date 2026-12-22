-- Phase 8, sous-étape 2 (EXP-028) : équiper une autre bombe dans l'arène de test, en écrivant son
-- nom de fichier dans la table des noms de pièces. ROM USA. Lancé par l'assistant.
--
-- Comme le pistolet (0x020C03A4) et les jambes (0x020C0754) : la bombe est demandée par son nom
-- de fichier (catégorie 9 : "bomb001") ; find_names.lua trouve 14 copies de "bomb001", dont une
-- dans la même zone de la table : 0x020C0CE4 [HYPOTHÈSE] (bomb_trace.lua la vérifie : lignes L).
--
-- Les autres relevés font `dofile` de ce fichier avec EQUIP_ONLY = true pour n'avoir que
-- `equip_bomb(nom)` (à appeler juste après savestate.load).

local BUS = "ARM9 System Bus"
local EQUIPPED_BOMB_NAME = 0x020C0CE4

function equip_bomb(name)
  assert(#name <= 7, "nom de bombe trop long : " .. name)
  for i = 0, 7 do
    local c = (i < #name) and string.byte(name, i + 1) or 0
    memory.write_u8(EQUIPPED_BOMB_NAME + i, c, BUS)
  end
end
