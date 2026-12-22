-- Intermède « ménage et optimisation », palier 4, pas 3 : l'en-tête de départ d'un film.
-- ROM USA. Repris par pickup_film.lua (dofile).
--
-- Image : la photo de l'échiquier avant de rejouer une partie. Prise au début du premier pas
-- du film (entrée d'UpdateCamera, juste avant la première ligne C), elle porte l'état que
-- notre simulation doit reprendre et que le film ne dit pas autrement. Prise dans le code du
-- jeu et non à une frontière d'image de l'émulateur : un tour à cheval sur deux images ne la
-- fausse pas.
--
-- Ligne rendue (champs nommés, séparés par « ; ») :
--   #;départ;image;poussée=x,y,z,x,y,z;réacteurs=a,b;horloges=sq,vis,tex,mat;combat=n
-- - poussée : S + 0xA0 de nos deux Robos (EXP-036) ;
-- - réacteurs : u16 S + 0x38AC de nos deux Robos (EXP-050) ;
-- - horloges : l'image (fx32) des 4 animations du décor, premier mot des objets d'animation
--   [A + 0x80], [A + 0x8C], [A + 0x98], [A + 0xA4] (squelette, visibilité, texture, matériau ;
--   A = r0 d'ArenaAnimStep, EXP-047) ; « - » sans animation dans la case, ou A inconnu ;
-- - combat : les tours de la phase 5 commencés jusqu'ici (lignes Ph, ce tour compris).
-- Lu par hadron_difftest::Start.

local BUS = "ARM9 System Bus"

local function u32(addr) return memory.read_u32_le(addr, BUS) end
local function i32(addr) return memory.read_s32_le(addr, BUS) end
local function vec(addr) return table.concat({ i32(addr), i32(addr + 4), i32(addr + 8) }, ",") end

-- `arena` : l'adresse A vue par ArenaAnimStep (nil si pas encore vue).
function start_header(frame, S, S2, arena, fight_turns)
  local clocks = {}
  for _, at in ipairs({ 0x80, 0x8C, 0x98, 0xA4 }) do
    local object = arena and u32(arena + at) or 0
    clocks[#clocks + 1] = (object ~= 0) and tostring(i32(object)) or "-"
  end
  return table.concat({
    "#", "départ", frame,
    "poussée=" .. vec(S + 0xA0) .. "," .. vec(S2 + 0xA0),
    "réacteurs=" .. memory.read_u16_le(S + 0x38AC, BUS) .. "," .. memory.read_u16_le(S2 + 0x38AC, BUS),
    "horloges=" .. table.concat(clocks, ","),
    "combat=" .. fight_turns,
  }, ";")
end
