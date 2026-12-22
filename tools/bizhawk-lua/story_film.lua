-- Phase 12, étape 12.4 (EXP-073) : le relevé allégé d'un film de l'histoire. ROM USA. Lancé par
-- L'assistant (story_releve.sh), avec une configuration à part (mkconfig.py).
--
-- Image : la chaîne de npc_film.lua (garage_film.lua, map_film.lua) pose ≈ 25 guets d'exécution,
-- et chacun est vérifié à chaque instruction de la console : 4 000 images coûtent 279 s, contre 43 s
-- pour le jeu seul (mesuré le 2026-12-04). Ici, seulement ce qu'il faut à l'histoire : les
-- commandes de script (un guet), le carnet de la carte de map_film.lua (deux guets : les tours, les
-- sons), et l'aide à 1 PV de npc_one_hp.lua (un guet). Un combat ou le Garage, s'ils deviennent
-- l'objet d'une partie, se relèvent à part, depuis l'état le plus proche.
--
-- Variables : celles de map_film.lua et de screens.lua (HADRON_OUT, HADRON_KEYS, HADRON_FRAMES,
-- HADRON_EVERY, HADRON_PROBE, HADRON_FIRST, HADRON_BASE…).
-- Sortie : celles de map_film.lua (map_film.log, captures… ; map_<N>/ et probe2d.log avec
-- HADRON_PROBE), plus
-- story_film.log :
--   #;départ;image de l'émulateur
--   SC;image du film;code;16 octets (hexa)   chaque commande exécutée (AdvScriptDispatchCmd,
--                                            0x02144954, ov003 ; r0 = la commande)
--   GD;image du film;jour;v6;v7;v8;v9        le jour et l'avancée de l'histoire, en fin d'image,
--                                            à chaque changement
--   GM;image du film;argent;expérience       idem
--   GS;image du film;état du jeu             0x020CEC0C, idem
-- Lancement : HADRON_ONE_HP=foe HADRON_SCRIPT=story_film.lua … --lua=…/npc_one_hp.lua

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
-- Repris depuis une sauvegarde (HADRON_FIRST, teleport_draw.sh) : la première image jouée est
-- `first`, la base est donc celle du film entier.
local base = tonumber(os.getenv("HADRON_BASE") or "")
  or (emu.framecount() - (tonumber(os.getenv("HADRON_FIRST") or "1") - 1))
local log = assert(io.open(DIR .. "story_film.log", "w"))
log:write("#;départ;", base, "\n")

local function u8(a) return memory.read_u8(a, BUS) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function film() return emu.framecount() - base end
local function w(...) log:write(table.concat({ ... }, ";"), "\n") end

-- Les commandes de script, seulement quand l'overlay 3 est chargé (l'instruction de l'entrée
-- d'AdvScriptDispatchCmd, push {r4, r5, lr}, lue dans ov003.bin, chargé en 0x02118020).
local DISPATCH = 0x02144954
event.on_bus_exec(function()
  if u32(DISPATCH) ~= 0xE92D4030 then return end
  local p = emu.getregister("ARM9 r0")
  local t = {}
  for k = 0, 15 do t[#t + 1] = string.format("%02X", u8(p + k)) end
  w("SC", film(), u8(p), table.concat(t))
end, DISPATCH, "StoryFilmDispatch")

-- En fin d'image : le jour et les variables 6 à 9, l'argent et l'expérience, l'état du jeu.
local GAME = 0x020CB4E8
local last = {}
local function changed(tag, now)
  if now ~= last[tag] then
    last[tag] = now
    w(tag, film(), now)
  end
end
event.onframeend(function()
  local day = tostring(memory.read_u16_le(GAME + 0x5340, BUS))
  for n = 6, 9 do day = day .. ";" .. s32(GAME + 0x2F24 + 4 * n) end
  changed("GD", day)
  changed("GM", s32(GAME + 0x18) .. ";" .. s32(GAME + 0x1C))
  changed("GS", tostring(u32(0x020CEC0C)))
  log:flush()
end)

-- Le carnet de la carte (map_film.lua, sans ses états 2D), puis les états 2D seulement si
-- HADRON_PROBE est donné : probe2d.lua pose ≈ 80 guets d'écriture (registres 2D, palettes, OAM,
-- DMA), qui coûtent plus que tout le reste ; ils se relèvent à part, sur quelques images.
MAP_FILM_LIBRARY = true
dofile("C:/hadron/tools/bizhawk-lua/map_film.lua")
local probes = os.getenv("HADRON_PROBE")
if probes and probes ~= "" then
  local at = {}
  for n in probes:gmatch("%d+") do at[#at + 1] = base + tonumber(n) end
  FILM_SCENE = "map"
  PROBE2D_AT = { map = at }
  PROBE2D_DIR = DIR
  PROBE2D_LIBRARY = true
  dofile("C:/hadron/tools/bizhawk-lua/probe2d.lua")
end
dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
