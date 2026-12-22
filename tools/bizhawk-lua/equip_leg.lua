-- Phase 8, sous-étape 2 (EXP-027) : équiper d'autres jambes dans l'arène de test, en écrivant
-- leur nom de fichier dans la table des noms de pièces. ROM USA. Lancé par l'assistant.
--
-- Comme pour le pistolet (equip_gun.lua, EXP-026 relevé 1) : le jeu demande les jambes par
-- leur nom de fichier (catégorie 11 : "leg001", traces/equip_LR_01.log). Pour la sauvegarde
-- combat-depart.State, la table des noms (loadout_dump.log) n'en a qu'une copie : la case
-- 0x020C0754 [HYPOTHÈSE] (legs_trace.lua la vérifie : lignes L).
--
-- Les autres relevés font `dofile` de ce fichier avec EQUIP_ONLY = true pour n'avoir que
-- `equip_leg(nom)` (à appeler juste après savestate.load).

local BUS = "ARM9 System Bus"
local EQUIPPED_LEG_NAME = 0x020C0754

function equip_leg(name)
  assert(#name <= 7, "nom de jambes trop long : " .. name)
  for i = 0, 7 do
    local c = (i < #name) and string.byte(name, i + 1) or 0
    memory.write_u8(EQUIPPED_LEG_NAME + i, c, BUS)
  end
end
