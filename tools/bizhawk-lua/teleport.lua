-- Phase 12, étape 12.4 (EXP-073, méthode « par commande », choix du développeur du 2026-12-06) :
-- la téléportation vers une scène. ROM USA. Lancé par l'assistant (teleport.sh), configuration à part.
--
-- Image : au lieu de jouer l'histoire jusqu'au jour d'une scène, on change la date sur le
-- calendrier du jeu, puis on glisse au directeur le billet de changement de carte (comme la
-- commande ChangeMap, voir maps_visit.lua) : la carte se recharge avec le script du jour voulu.
-- Une fois le héros libre, on passe la main au script suivant (HADRON_NEXT) : le pilote
-- (story_play.lua, qui note les touches) ou le relevé (teleport_releve.lua : la photo de départ,
-- puis story_film.lua avec ces touches).
--
-- Écritures, dans la mémoire de l'émulateur, au premier tour où le directeur est libre :
--   le jour du script (bloc de partie + 0x5340, u16) et la variable 6 (le jour des Condition) ;
--   les variables de HADRON_VARS ;
--   le billet (état 0x19, carte visée et courante, passage d'arrivée : celui d'une partie neuve,
--   MapTableFindReturnWarp(id, 0), comme maps_visit.lua).
--
-- Variables :
--   HADRON_DAY    le jour (0 à 22)
--   HADRON_MAP    le n° de la carte (0 à 180)
--   HADRON_VARS   facultatif : « n=v,n=v » d'autres variables de partie
--   HADRON_POKE   facultatif : « décalage=octet,… » (hexadécimal) écrits dans le bloc de partie
--                 (0x020CB4E8 + décalage, négatif permis : -22B3 à -22B1, les touches, la main et la
--                 caméra du bloc système) : des pièces ou des objets que la scène demande
--   HADRON_PALFADE facultatif : le banc d'essai de PalFade (le mode imposé, voir plus bas)
--   HADRON_NEXT   le script à lancer une fois le héros libre 40 images de suite
--   HADRON_OUT    le dossier de sortie (terminé par « / ») ; teleport.log :
--     #;départ;image                l'image de l'émulateur au chargement
--     B;image                       le billet posé (image de l'émulateur)
--     F;image                       le héros libre : la main passe à HADRON_NEXT

local BUS = "ARM9 System Bus"
local OUT = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local DAY = assert(tonumber(os.getenv("HADRON_DAY") or ""), "HADRON_DAY absente")
local ID = assert(tonumber(os.getenv("HADRON_MAP") or ""), "HADRON_MAP absente")
local NEXT = assert(os.getenv("HADRON_NEXT"), "HADRON_NEXT absente")
local GAME = 0x020CB4E8
local VARS = GAME + 0x2F24
local TABLE = 0x02162AA8 -- la table des cartes (overlay 3), cases de 0x18 octets
local COUNT = 181

local log = assert(io.open(OUT .. "teleport.log", "w"), "dossier de sortie absent : " .. OUT)
local function w(...) log:write(table.concat({ ... }, ";"), "\n"); log:flush() end
w("#", "départ", emu.framecount())

local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function cstr(a)
  local t = {}
  for k = 0, 63 do
    local b = memory.read_u8(a + k, BUS)
    if b == 0 then break end
    t[#t + 1] = string.char(b)
  end
  return table.concat(t)
end
local function entry(id) return TABLE + 0x18 * id end
local function find_by_name(name)
  for id = 0, COUNT - 1 do
    if cstr(u32(entry(id))) == name then return id end
  end
  return 0
end
-- MapTableFindReturnWarp(id, 0) : le passage de la carte voisine qui ramène vers `id` (le dernier).
local function return_warp(id)
  local e = entry(id)
  if memory.read_s8(e + 0x10, BUS) <= 0 then return 0 end
  local s = entry(find_by_name(cstr(u32(u32(e + 4) + 4))))
  local name, found = cstr(u32(e)), 0
  for k = 0, memory.read_s8(s + 0x10, BUS) - 1 do
    local wp = u32(s + 4) + k * 0x20
    if cstr(u32(wp + 4)) == name then found = wp end
  end
  return found
end

local function director()
  local d = u32(0x02167190)
  if d < 0x02000000 or d >= 0x02400000 then return nil end
  return d
end
local function state()
  local d = director()
  return d and s32(d + 0x1CC) or -1
end

-- Le billet, à l'entrée d'AdvDirectorMapLoadStates (en tête de chaque tour), au premier tour
-- libre ; ce même appel traite alors l'état 0x19.
local posted = false
event.on_bus_exec(function()
  if posted then return end
  local d = director()
  if not d or s32(d + 0x1CC) ~= 0 then return end
  memory.write_u16_le(GAME + 0x5340, DAY, BUS)
  memory.write_s32_le(VARS + 4 * 6, DAY, BUS)
  for n, v in (os.getenv("HADRON_VARS") or ""):gmatch("(%d+)=(%-?%d+)") do
    memory.write_s32_le(VARS + 4 * tonumber(n), tonumber(v), BUS)
  end
  for at, v in (os.getenv("HADRON_POKE") or ""):gmatch("(%-?%x+)=(%x+)") do
    memory.write_u8(GAME + tonumber(at, 16), tonumber(v, 16), BUS)
  end
  memory.write_s32_le(d + 0x1CC, 0x19, BUS)
  memory.write_s32_le(d + 0x1A0, ID, BUS)
  memory.write_s32_le(0x020CEC18, ID, BUS)
  memory.write_s32_le(0x020CEC14, ID, BUS)
  memory.write_s32_le(u32(0x021671F4), ID, BUS) -- MapGetCurrentId
  memory.write_u32_le(d + 0x370, return_warp(ID), BUS)
  posted = true
  w("B", emu.framecount())
end, 0x02137604, "TeleportTicket")

-- Banc d'essai de PalFade (HADRON_PALFADE = 1 blanc, 3 gris, 4 sépia, 5 négatif) : à l'entrée
-- d'AdvScriptCmdPalFade (r0 : la commande), l'octet du mode réécrit dans le script chargé : ce
-- mode pour un fondu vers la teinte pleine (+4 = 0x1F), 6 (garder le mélange) pour un retour.
-- Le jeu joue alors lui-même, cran par cran, une teinte que ses scènes ne montrent qu'en un tour.
local TINT = tonumber(os.getenv("HADRON_PALFADE") or "")
if TINT then
  event.on_bus_exec(function()
    local cmd = emu.getregister("ARM9 r0")
    local full = memory.read_u8(cmd + 4, BUS) == 0x1F
    memory.write_u8(cmd + 3, full and TINT or 6, BUS)
  end, 0x0213CB58, "PalFadeTint")
end

-- Le héros libre 40 images de suite après le billet : le directeur à l'état 0 et aucun script
-- en cours (D + 8 nul ; un Wait laisse l'état à 0) : les scènes d'arrivée sont jouées (la photo
-- de départ doit tomber entre deux scènes).
local function idle()
  local d = director()
  return d and s32(d + 0x1CC) == 0 and u32(d + 8) == 0
end
local calm = 0
for _ = 1, 3000 do
  emu.frameadvance()
  if posted and idle() then calm = calm + 1 else calm = 0 end
  if calm >= 40 then break end
end
w("F", emu.framecount())
log:close()
event.unregisterbyname("TeleportTicket")
dofile(NEXT)
