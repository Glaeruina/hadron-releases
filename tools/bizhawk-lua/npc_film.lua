-- Phase 11, étape 11.4, partie a (EXP-070) : le film du combat libre de la ville du parc (boyc,
-- n° 20, eve_freebattle01), du dialogue au retour sur la carte. ROM USA. Lancé par l'assistant avec une
-- configuration de BizHawk à part (--config, dossier des sauvegardes à soi).
--
-- Image : garage_film.lua filme déjà la carte (HADRON_MAP=1 : map_film.lua), le Garage, le combat
-- et les deux écrans, avec les états 2D aux images choisies. On y ajoute un carnet pour ce qui est
-- nouveau : le script de la carte (le dialogue et sa question), l'écran d'avant-combat (ready3),
-- les boucles supérieures qui enchaînent les écrans, le panneau de fin (TRY AGAIN?) et l'argent.
-- Pour le film de la défaite : npc_one_hp.lua avec HADRON_SCRIPT=npc_film.lua (nos PV à 1).
--
-- Sortie (dossier <HADRON_OUT> et ses sous-dossiers garage_<N>/ à créer avant ; N = image de
-- l'émulateur, celle du départ + l'image du film) : celles de garage_film.lua et map_film.lua
-- (screens.log, <image>.png, probe2d.log, garage.log, map_film.log…), plus npc_film.log :
--   #;départ;image de l'émulateur
--   SC;image du film;code;16 octets (hexa)  chaque commande exécutée (AdvScriptDispatchCmd,
--                                           0x02144954, ov003 ; r0 = la commande, octet 0 = son code)
--   UL;image du film;adresse (hexa)         UpperLoopInitFromRequest (0x02015B9C ; r1 = l'état)
--   US;image du film;état suivant (+4);combats (+0xD80);victoires (+0xD98)   en fin d'image,
--                                           à chaque changement
--   RQ;image du film;64 mots de la demande (r0 ; hexa)    entrée de ReadyScreenMain (0x0201E0DC)
--   RT;image du film;résultat (+4);marche (+8);effets (+0xC);choix (+0x10);état (+0x14);
--     rangée (+0x18);+0x1C;page (+0x2C);+0x30;+0x34;+0x38;FramesSinceLastTick (0x020C85AC)
--                                           entrée de ReadyScreenStep (0x0201D140 ; r0 = l'écran)
--   RG;16 mots de g_pad (0x020C85F4)        la manette lue par ce tour (après RT)
--   EP;image du film;P + 0 à + 0x2F (hexa)  le panneau de fin (entrée d'EndPanelUpdate,
--                                           0x02010670 ; r0 = P), à chaque changement
--   GV;image du film;v[0x51];v[0x71];v[0x7F]   variables de partie (12.2 c1), en fin d'image, à chaque changement
--   GD;image du film;jour;v6;v7;v8;v9      le jour et l'avancée de l'histoire (12.4, EXP-073), idem
--   GM;image du film;argent;expérience      bloc de partie 0x020CB4E8 + 0x18, + 0x1C, en fin
--                                           d'image, à chaque changement
--   ES;image du film;ligne de balayage;étape (+0x2164);compteur (+0x2168)   chaque pas de la
--                                           scène de fin (entrée de 0x0200D684 ; r0 = la scène),
--                                           12.2 d3 (EXP-071)
-- Lancement :
--   HADRON_OUT=… HADRON_FRAMES=8400 HADRON_EVERY=1 HADRON_KEYS=…/npc_win.keys HADRON_PROBE=… HADRON_MAP=1
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--config=<copie de config.ini>"
--   "--load-state=C:/Emulators/BizHawk/NDS/State/explo-map.State"
--   "--lua=C:/hadron/tools/bizhawk-lua/npc_film.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local base = tonumber(os.getenv("HADRON_BASE") or "") or emu.framecount() -- HADRON_BASE : un morceau d'un long film (EXP-073)
local log = assert(io.open(DIR .. "npc_film.log", "w"))
log:write("#;départ;", base, "\n")

local function u8(a) return memory.read_u8(a, BUS) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function film() return emu.framecount() - base end
local function w(...) log:write(table.concat({ ... }, ";"), "\n") end
local function hex_words(a, n)
  local t = {}
  for k = 0, n - 1 do t[#t + 1] = string.format("%08X", u32(a + 4 * k)) end
  return table.concat(t, ";")
end
local function hex_bytes(a, n)
  local t = {}
  for k = 0, n - 1 do t[#t + 1] = string.format("%02X", u8(a + k)) end
  return table.concat(t)
end

-- Chaque pas de la scène de fin (code de l'ARM9, toujours en place), avec la ligne de balayage
-- (VCOUNT) : on voit combien de pas tombent dans chaque image.
event.on_bus_exec(function()
  local scene = reg(0)
  w("ES", film(), memory.read_u16_le(0x04000006, BUS), s32(scene + 0x2164), s32(scene + 0x2168))
end, 0x0200D684, "NpcFilmEndStep")

-- Le script de la carte : on ne parle que quand l'overlay 3 est chargé, reconnu à l'instruction de
-- l'entrée d'AdvScriptDispatchCmd (push {r4, r5, lr}, lue dans ov003.bin, chargé en 0x02118020 ;
-- avant le 2026-12-04, lue au départ sur la carte : un film depuis l'allumage gardait un faux mot).
local DISPATCH = 0x02144954
local dispatch_word = 0xE92D4030
local upper = nil -- l'état d'UpperLoopB (UpperLoopState), connu à son initialisation
event.on_bus_exec(function()
  if u32(DISPATCH) ~= dispatch_word then return end
  -- De retour sur la carte : l'état des boucles supérieures est libéré, on ne le lit plus.
  upper = nil
  local p = reg(0)
  w("SC", film(), u8(p), hex_bytes(p, 16))
end, DISPATCH, "NpcFilmScriptCmd")

-- Les boucles supérieures.
event.on_bus_exec(function()
  upper = reg(1)
  w("UL", film(), string.format("%08X", upper))
end, 0x02015B9C, "NpcFilmUpperInit")

-- L'écran d'avant-combat.
event.on_bus_exec(function()
  w("RQ", film(), hex_words(reg(0), 64))
end, 0x0201E0DC, "NpcFilmReadyMain")
event.on_bus_exec(function()
  local r = reg(0)
  w("RT", film(), s32(r + 4), s32(r + 8), s32(r + 0xC), s32(r + 0x10), s32(r + 0x14), s32(r + 0x18),
    s32(r + 0x1C), s32(r + 0x2C), s32(r + 0x30), s32(r + 0x34), s32(r + 0x38), s32(0x020C85AC))
  log:write("RG;", hex_words(0x020C85F4, 16), "\n")
end, 0x0201D140, "NpcFilmReadyStep")

-- M6-c0, lot d : l'écran Mission Battle de Notes, à chaque tour (entrée de MissionCheckStep, ov003
-- 0x02125AA0 ; r0 = l'écran) : MK;image;état;tours (+0xC);groupe (+0x18);rang (+0x19);ligne, haut,
-- colonne, rangée (bas + 8 à + 0xB);drapeaux du haut (+0x1D) et du bas (+0x31);luminosités.
event.on_bus_exec(function()
  if u32(0x02125AA0) ~= 0xE92D41F0 then return end
  local s = reg(0)
  local top, bottom = u32(s + 4), u32(s + 8)
  w("MK", film(), s32(s), s32(s + 0xC), u8(s + 0x18), u8(s + 0x19), u8(bottom + 8), u8(bottom + 9),
    u8(bottom + 0xA), u8(bottom + 0xB), u8(top + 0x1D), u8(bottom + 0x31),
    memory.read_s8(top + 0x1C, BUS), memory.read_s8(bottom + 0x30, BUS))
end, 0x02125AA0, "NpcFilmMissionCheck")

-- Le panneau de fin.
local panel_last = nil
event.on_bus_exec(function()
  local now = hex_bytes(reg(0), 0x30)
  if now ~= panel_last then
    panel_last = now
    w("EP", film(), now)
  end
end, 0x02010670, "NpcFilmEndPanel")

-- En fin d'image : l'état des boucles supérieures et l'argent.
local GAME = 0x020CB4E8
local upper_last, money_last, vars_last, day_last = nil, nil, nil, nil
event.onframeend(function()
  if upper then
    local now = table.concat({ s32(upper + 4), s32(upper + 0xD80), s32(upper + 0xD98) }, ";")
    if now ~= upper_last then
      upper_last = now
      w("US", film(), now)
      -- État 0 : la boucle sort et libère son état (relevé du 2026-11-30 : des valeurs sans sens
      -- juste après) ; on ne le lit plus.
      if s32(upper + 4) == 0 then upper = nil end
    end
  end
  local money = s32(GAME + 0x18) .. ";" .. s32(GAME + 0x1C)
  if money ~= money_last then
    money_last = money
    w("GM", film(), money)
  end
  -- 12.2 c1 (EXP-071) : les variables de partie de la scène de girlb (0x51 PartDirt, 0x71
  -- Choice, 0x7F son étape ; GameVarGet : bloc + 0x2F24 + 4 n).
  local vars = s32(GAME + 0x2F24 + 4 * 0x51) .. ";" .. s32(GAME + 0x2F24 + 4 * 0x71) .. ";"
    .. s32(GAME + 0x2F24 + 4 * 0x7F)
  if vars ~= vars_last then
    vars_last = vars
    w("GV", film(), vars)
  end
  -- 12.4 (EXP-073) : le jour (bloc + 0x5340, 16 bits) et les variables 6 à 9 (l'avancée du jour).
  local day = memory.read_u16_le(GAME + 0x5340, BUS)
  for n = 6, 9 do day = day .. ";" .. s32(GAME + 0x2F24 + 4 * n) end
  if day ~= day_last then
    day_last = day
    w("GD", film(), day)
  end
  log:flush()
end)

-- 12.5, l'arcade : son carnet (arcade.log), avec HADRON_ARCADE=1.
if os.getenv("HADRON_ARCADE") == "1" then dofile("C:/hadron/tools/bizhawk-lua/arcade_probe.lua") end
-- 12.5, la survie : son carnet (survive.log), avec HADRON_SURVIVE=1.
if os.getenv("HADRON_SURVIVE") == "1" then dofile("C:/hadron/tools/bizhawk-lua/surv_probe.lua") end
-- 12.5, le combat libre de la borne : son carnet (free.log), avec HADRON_FREE=1.
if os.getenv("HADRON_FREE") == "1" then dofile("C:/hadron/tools/bizhawk-lua/free_probe.lua") end

-- Le reste : la carte, le Garage, le combat, les états 2D et les captures.
dofile("C:/hadron/tools/bizhawk-lua/garage_film.lua")
