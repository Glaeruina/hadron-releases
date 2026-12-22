-- Phase 8, sous-étape 2 (EXP-030) : équiper un autre pod dans l'arène de test, en écrivant son
-- nom de fichier dans la table des noms de pièces. ROM USA. Lancé par l'assistant.
--
-- Comme le pistolet (0x020C03A4), les jambes (0x020C0754) et la bombe (0x020C0CE4) : le pod est
-- demandé par son nom de fichier (catégorie 10 : "pod001") ; find_names.lua (EXP-028, relevé 6)
-- trouve la copie de "pod001" de la table en 0x020C08AC [HYPOTHÈSE] (pod_trace.lua la vérifie :
-- lignes L).
--
-- Les autres relevés font `dofile` de ce fichier avec EQUIP_ONLY = true pour n'avoir que
-- `equip_pod(nom)` (à appeler juste après savestate.load).

local BUS = "ARM9 System Bus"
local EQUIPPED_POD_NAME = 0x020C08AC

function equip_pod(name)
  assert(#name <= 7, "nom de pod trop long : " .. name)
  for i = 0, 7 do
    local c = (i < #name) and string.byte(name, i + 1) or 0
    memory.write_u8(EQUIPPED_POD_NAME + i, c, BUS)
  end
end
