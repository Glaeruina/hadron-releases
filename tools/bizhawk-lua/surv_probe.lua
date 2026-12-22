-- Phase 12, étape 12.5, la survie (S1) : le carnet du mode survie (SurvivalBattle, état du jeu
-- 0x30, UpperLoopB en demande 6). ROM USA. Chargé par npc_film.lua quand HADRON_SURVIVE=1
-- (teleport_fight.sh), ou par surv_screens.lua (le relevé léger).
--
-- Image : la survie est une file d'adversaires tirée au sort à l'entrée, et un escalier qu'on
-- monte d'une marche par victoire. On note le tirage (la table des 90 adversaires), l'adversaire
-- choisi avant chaque combat, les mots de l'écran de l'escalier qui changent, et ce que la série
-- rend à la sortie (victoires, argent, issue), avec les cases de la partie qui en dépendent.
--
-- Sortie : <HADRON_OUT>survive.log (images comptées depuis le chargement du script) :
--   T;image;état du générateur (hexa)     entrée de FoeShuffleTableCreate (0x02065DC4)
--   Q;image;90 numéros                    la table tirée et triée, à la fin de cette image
--   F;image;L;victoires;victoires mod 100;abandon ou défaite (+0xD48);adversaire;générateur;générateur d'avant
--                                         fin de l'image où l'adversaire est choisi (0x02014F80,
--                                         r0 = L, l'état d'UpperLoopB ; nom en L + 0xCB8 ; le générateur d'avant : à cette entrée)
--   U;image;V;victoires                   première image d'un écran de l'escalier (son pas de
--                                         chaque tour, 0x02154400, r0 = V ; victoires = [[V] + 8])
--   V;image;n=valeur,…                    les mots de V qui ont changé (0x00 à 0x18, et la
--                                         luminosité 0x2054 à 0x207C ; décalages et valeurs hexa)
--   X;image;V                             l'écran n'a plus tourné : V oublié
--   R;image;victoires;+0xD48;argent rendu;victoires rendues;issue
--                                         sortie d'UpperLoopShutdownWriteResult (0x02015B94)
--   G;image;argent;record;v59;v5A;v5B;vC8 l'argent de la partie (+0x18), le record (+0xB20) et
--                                         les variables du script, quand l'un d'eux change

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local slog = assert(io.open(DIR .. "survive.log", "w"), "dossier de sortie absent : " .. DIR)
local sbase = emu.framecount()
local function sw(...) slog:write(table.concat({ ... }, ";"), "\n") end
local function sf() return emu.framecount() - sbase end
local function su32(a) return memory.read_u32_le(a, BUS) end
local function ss32(a) return memory.read_s32_le(a, BUS) end
local function sname(a)
  local t = {}
  for k = 0, 7 do
    local b = memory.read_u8(a + k, BUS)
    if b == 0 then break end
    t[#t + 1] = string.char(b)
  end
  return table.concat(t)
end

local GAME, RAND, TABLE_PTR = 0x020CB4E8, 0x020C85B0, 0x020D835C
local VARS = GAME + 0x2F24
local drawn, picked = false, nil
local V, v_frame, v_last, g_last = nil, -100, {}, ""

event.on_bus_exec(function()
  sw("T", sf(), string.format("%08X", su32(RAND)))
  drawn = true
end, 0x02065DC4, "FoeShuffleTableCreate")

local picked_rand = 0
event.on_bus_exec(function()
  picked, picked_rand = emu.getregister("ARM9 r0"), su32(RAND)
end, 0x02014F80, "SurviveLoadFoeSheet")
-- La sortie d'UpperLoopShutdownWriteResult (0x02015B94, r4 = L) : la demande est sur la pile de
-- GameFlowLoop, lue ici même (à la fin de l'image elle est déjà réemployée).
event.on_bus_exec(function()
  local l = emu.getregister("ARM9 r4")
  local a = su32(l)
  if ss32(a) ~= 6 then return end
  sw("R", sf(), ss32(l + 0xD98), ss32(l + 0xD48), ss32(a + 0x38), ss32(a + 0x3C), ss32(a + 0x40))
end, 0x02015B94, "UpperLoopShutdownWriteResult")

event.on_bus_exec(function()
  -- La même adresse appartient à un autre overlay hors de la carte : « stmdb sp!, {r4, lr} ».
  if su32(0x02154400) ~= 0xE92D4010 then return end
  local v = emu.getregister("ARM9 r0")
  if V ~= v or sf() - v_frame > 4 then
    V, v_last = v, {}
    sw("U", sf(), string.format("%08X", V), ss32(su32(V) + 8))
  end
  v_frame = sf()
end, 0x02154400, "StairsStep")

-- HADRON_SURVIVE_SHOTS=1 : screens.lua ne prend ses captures que pendant la vie d'un écran de
-- l'escalier (le reste du film est seulement joué).
if os.getenv("HADRON_SURVIVE_SHOTS") == "1" then
  SHOT_GATE = function() return V ~= nil end
end

event.onframeend(function()
  if drawn then
    local t, p = {}, su32(TABLE_PTR)
    for k = 0, 89 do t[#t + 1] = ss32(p + 4 * k) end
    sw("Q", sf(), table.concat(t, ","))
    drawn = false
  end
  if picked then
    sw("F", sf(), string.format("%08X", picked), ss32(picked + 0xD98), ss32(picked + 0xD4C),
      ss32(picked + 0xD48), sname(picked + 0xCB8), string.format("%08X", su32(RAND)),
      string.format("%08X", picked_rand))
    picked = nil
  end
  if V then
    if sf() - v_frame > 1 then
      sw("X", sf(), string.format("%08X", V))
      V = nil
    else
      local out = {}
      local function span(from, to)
        for k = from, to, 4 do
          local x = su32(V + k)
          if v_last[k] ~= x then
            v_last[k] = x
            out[#out + 1] = string.format("%X=%X", k, x)
          end
        end
      end
      span(0, 0x18)
      span(0x2054, 0x207C)
      if #out > 0 then sw("V", sf(), table.concat(out, ",")) end
    end
  end
  local g = table.concat({ ss32(GAME + 0x18), ss32(GAME + 0xB20), ss32(VARS + 4 * 0x59),
    ss32(VARS + 4 * 0x5A), ss32(VARS + 4 * 0x5B), ss32(VARS + 4 * 0xC8) }, ";")
  if g ~= g_last then
    g_last = g
    sw("G", sf(), g)
  end
  slog:flush()
end)
