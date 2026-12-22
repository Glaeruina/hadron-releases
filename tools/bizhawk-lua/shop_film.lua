-- Phase 12, étape 12.4, la boutique, partie c : le carnet des deux boutiques, tour par tour.
-- ROM USA. Chargé par shop_releve.lua (bibliothèque : pose ses guets, puis rend la main).
--
-- Image : le jeu tient un cahier pour chaque boutique (l'état, le rayon, le curseur…) ; à chaque
-- tour, juste avant que le jeu fasse son pas, on recopie la page. Notre simulation refera le même
-- pas avec les mêmes touches et devra écrire la même page au tour suivant.
--
-- Guets (overlay 3 vérifié par les trois premières instructions, stmdb/mov/ldr) :
--   PartsShopFadeStep 0x0211FCAC (r0 = l'objet du haut : sa luminosité A en +8) ;
--   PartsShopStep     0x02120584 (r0 = la scène PartsShop) ;
--   ItemShopStep      0x0211D94C (r0 = le contexte : état, objet du haut, scène ItemShop) ;
--   RandNext          0x0203FF74 (r0 = la borne ; l'état du générateur en 0x020C85B0).
-- Sortie : <HADRON_OUT>shop_film.log, champs séparés par « ; » :
--   #;départ;image de l'émulateur
--   P;image;état;rayon;curseur;haut;lignes;réponse;attente;lumB;lumA;vitesse;sale;rayons(6);argent;manette
--   I;image;état;case;réponse;attente;lumB;lumA;vitesse;sale;boîtes(8);vitrine;minuteur;prête;argent;manette
-- manette : g_pad (0x020C85F4, 0x20 octets en hexadécimal : +2 appuyées, +4 relâchées, +6 tenues,
-- +8 les 12 compteurs de répétition)
--   Q;image;OAM du moteur B;palette des sprites du moteur B;OAM du moteur A (boutique d'objets, partie d3)
--   R;image;borne;état du générateur (avant le tirage)

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local base = tonumber(os.getenv("HADRON_BASE") or "") or emu.framecount()
local log = assert(io.open(DIR .. "shop_film.log", "w"))
log:write("#;départ;", base, "\n")

local function u8(a) return memory.read_u8(a, BUS) end
local function s8(a) return memory.read_s8(a, BUS) end
local function u16(a) return memory.read_u16_le(a, BUS) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function film() return emu.framecount() - base end
local function w(...) log:write(table.concat({ ... }, ";"), "\n") end

local GAME = 0x020CB4E8
local PAD = 0x020C85F4
local function common()
  local t = {}
  for k = 0, 0x1F do t[#t + 1] = string.format("%02X", u8(PAD + k)) end
  return s32(GAME + 0x18), table.concat(t)
end

-- L'overlay 3 est-il chargé à cette adresse ? (stmdb sp!, {r4, lr} ; mov r4, r0 ; ldr r1, [r4])
local function ov003(addr)
  return u32(addr) == 0xE92D4010 and u32(addr + 4) == 0xE1A04000 and u32(addr + 8) == 0xE5941000
end

local parts_top = 0
event.on_bus_exec(function()
  if u32(0x0211FCAC) ~= 0xE92D4000 or u32(0x0211FCB0) ~= 0xE24DD004 then return end -- stmdb sp!, {lr} ; sub sp, sp, #4
  parts_top = emu.getregister("ARM9 r0")
end, 0x0211FCAC, "ShopFilmPartsTop")

event.on_bus_exec(function()
  if not ov003(0x02120584) then return end
  local s = emu.getregister("ARM9 r0")
  local counts = {}
  for k = 0, 5 do counts[#counts + 1] = u8(s + 0x547C + k) end
  local money, pad = common()
  w("P", film(), s32(s), u8(s + 0x5479), u8(s + 0x547A), u8(s + 0x5483), u8(s + 0x5482), u8(s + 0x547B),
    u16(s + 6), s8(s + 8), parts_top ~= 0 and s8(parts_top + 8) or "?", u8(s + 0x54F0), u8(s + 0x5478),
    table.concat(counts, ","), money, pad)
  -- Partie d : l'OAM du moteur B telle qu'affichée (0x07000400, cases 0 à 0x7F : attributs 0 à 2)
  -- et les couleurs 12 à 15 de sa palette des sprites (0x05000618).
  local oam = {}
  for k = 0, 0x7F do
    local a = 0x07000400 + 8 * k
    oam[#oam + 1] = string.format("%04X%04X%04X", u16(a), u16(a + 2), u16(a + 4))
  end
  local pal = {}
  for k = 0, 3 do pal[#pal + 1] = string.format("%04X", u16(0x05000618 + 2 * k)) end
  w("O", film(), table.concat(oam), table.concat(pal), s32(s + 0x54C0))
end, 0x02120584, "ShopFilmParts")

event.on_bus_exec(function()
  if not ov003(0x0211D94C) then return end
  local c = emu.getregister("ARM9 r0")
  local top, s = u32(c + 4), u32(c + 8)
  local boxes = {}
  for k = 0, 7 do boxes[#boxes + 1] = s32(s + 0x548C + 4 * k) end
  local v = s + 0x3A38
  local money, pad = common()
  w("I", film(), s32(c), u8(s + 0x5489), u8(s + 0x548A), u16(s + 6), s8(s + 8), s8(top + 8), u8(s + 0x54C0),
    u8(s + 0x5488), table.concat(boxes, ","), s32(v + 0x1900), s32(v + 0x1908), s32(v + 0x1904), money, pad)
  -- Partie d3 : l'OAM des deux moteurs telle qu'affichée (B en 0x07000400, A en 0x07000000 ; cases
  -- 0 à 0x7F, attributs 0 à 2) et la palette des sprites du moteur B (0x05000600, 256 couleurs).
  local function oam_of(base)
    local t = {}
    for k = 0, 0x7F do
      local a = base + 8 * k
      t[#t + 1] = string.format("%04X%04X%04X", u16(a), u16(a + 2), u16(a + 4))
    end
    return table.concat(t)
  end
  local pal = {}
  for k = 0, 0xFF do pal[#pal + 1] = string.format("%04X", u16(0x05000600 + 2 * k)) end
  w("Q", film(), oam_of(0x07000400), table.concat(pal), oam_of(0x07000000))
end, 0x0211D94C, "ShopFilmItems")

event.on_bus_exec(function()
  w("R", film(), emu.getregister("ARM9 r0"), string.format("%08X", u32(0x020C85B0)))
end, 0x0203FF74, "ShopFilmRand")

-- Partie d4 (les restes des fondus) : la ligne de balayage à chaque entrée de pas
-- (V;image;VCOUNT, juste après sa ligne P ou I) et chaque écriture de la luminosité des deux
-- moteurs (MB;image;VCOUNT;moteur A ou B;valeur, MASTER_BRIGHT en 0x0400006C et 0x0400106C).
local function vcount() return memory.read_u16_le(0x04000006, BUS) end
event.on_bus_exec(function()
  if ov003(0x02120584) then w("V", film(), vcount()) end
end, 0x02120584, "ShopFilmPartsLine")
event.on_bus_exec(function()
  if ov003(0x0211D94C) then w("V", film(), vcount()) end
end, 0x0211D94C, "ShopFilmItemsLine")
for _, reg in ipairs({ { 0x0400006C, "A" }, { 0x0400106C, "B" } }) do
  event.on_bus_write(function(_, value)
    w("MB", film(), vcount(), reg[2], string.format("%04X", (value or 0) & 0xFFFF))
  end, reg[1], "ShopFilmBright" .. reg[2])
end

-- À l'avant-dernière image du film (screens.lua quitte après HADRON_FRAMES images) : le bloc de
-- partie en mémoire (game_end.bin), pour les pièces et les dioramas achetés.
local last = tonumber(os.getenv("HADRON_FRAMES") or "0") - 1
event.onframeend(function()
  log:flush()
  if film() ~= last then return end
  local block = memory.read_bytes_as_array(GAME, 0x56B8, BUS)
  local bytes = {}
  for k = 1, #block do bytes[k] = string.char(block[k]) end
  local f = assert(io.open(DIR .. "game_end.bin", "wb"))
  f:write(table.concat(bytes))
  f:close()
end)
