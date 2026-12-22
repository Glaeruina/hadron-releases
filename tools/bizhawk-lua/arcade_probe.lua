-- Phase 12, étape 12.5, l'arcade (A1) : le carnet du mode arcade (ArcadeRun, état du jeu 0xC).
-- ROM USA. Chargé par npc_film.lua quand HADRON_ARCADE=1 (teleport_fight.sh), avant garage_film.lua.
--
-- Image : l'arcade vit dans trois mémoires. La fiche de la séance (S, 0x1BC octets sur la pile de
-- GameFlowLoop : le parcours, les scores des combats, les pièces employées), l'écran de l'arcade
-- (V, 0x3A5C octets alloués : le choix du parcours, le classement, et le panneau de score de fin
-- de chaque combat) et les cases de l'arcade dans la partie (records, drapeaux). On note chaque mot
-- qui change, image par image, et ce que le calcul du score reçoit.
--
-- Sortie : <HADRON_OUT>arcade.log (images comptées depuis le chargement du script) :
--   A;image;S                    entrée d'ArcadeModeRun (0x02129010, r1 = S)
--   U;image;V;mode               entrée de l'ouverture de l'écran (0x02129F88, r0 = V ; mode = [V]),
--                                ou d'ArcadeEndPanelCreate (0x02128EA0, r0 = V ; mode « fin »)
--   X;image;V                    entrée d'ArcadeScreenDestroy (0x0212A118, r0 = V) : V oublié
--   E;image;V;S;E;mots de E (0x00 à 0x68, hexa);5 noms (E + 0x38 + 8 n)
--                                entrée d'ArcadeEndPanelComputeScore (0x02128224, r0 = V ; E = V + 0x3894,
--                                la demande de la scène de fin ; S = V + 0x3890)
--   P;image;mots V + 0x3840 à 0x3864 (le détail du score), à la fin de l'image du calcul
--   S;image;n=valeur,…           les mots de S qui ont changé (n = décalage en octets, hexa ; valeurs hexa)
--   V;image;n=valeur,…           les mots de V qui ont changé (0x00 à 0x100 et 0x3830 à 0x3870)
--   G;image;n=valeur,…           les mots de la partie qui ont changé (bloc 0x020CB4E8 + 0x2EEC à 0x2F24)

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local alog = assert(io.open(DIR .. "arcade.log", "w"), "dossier de sortie absent : " .. DIR)
local abase = emu.framecount()
local function aw(...) alog:write(table.concat({ ... }, ";"), "\n") end
local function af() return emu.framecount() - abase end
local function au32(a) return memory.read_u32_le(a, BUS) end
local function cname(a)
  local t = {}
  for k = 0, 7 do
    local b = memory.read_u8(a + k, BUS)
    if b == 0 then break end
    t[#t + 1] = string.char(b)
  end
  return table.concat(t)
end

local S, V, P = nil, nil, nil
local s_last, v_last, g_last = {}, {}, {}
local GAME = 0x020CB4E8

-- HADRON_ARCADE_SHOTS=1 (demande du développeur du 2026-12-07 : ne capturer que ce qu'on n'a
-- jamais vu) : screens.lua ne prend ses captures que pendant la vie d'un écran de l'arcade (le
-- choix du parcours, la page Score, le panneau de score de fin d'un combat, le classement), de son
-- ouverture à ArcadeScreenDestroy. Le reste du film (carte, avant-combat, combats) est seulement joué.
if os.getenv("HADRON_ARCADE_SHOTS") == "1" then
  SHOT_GATE = function() return V ~= nil end
end

event.on_bus_exec(function()
  S = emu.getregister("ARM9 r1")
  s_last = {}
  aw("A", af(), string.format("%08X", S))
end, 0x02129010, "ArcadeModeRun")

event.on_bus_exec(function()
  V = emu.getregister("ARM9 r0")
  v_last = {}
  aw("U", af(), string.format("%08X", V), au32(V))
end, 0x02129F88, "ArcadeScreenOpen")

-- Le panneau de score de fin d'un combat (cas 5 d'EndSceneMain) s'ouvre sans 0x02129F88.
event.on_bus_exec(function()
  V = emu.getregister("ARM9 r0")
  v_last = {}
  aw("U", af(), string.format("%08X", V), "fin")
end, 0x02128EA0, "ArcadeEndPanelCreate")

event.on_bus_exec(function()
  local v = emu.getregister("ARM9 r0")
  aw("X", af(), string.format("%08X", v))
  if v == V then V = nil end
end, 0x0212A118, "ArcadeScreenDestroy")

event.on_bus_exec(function()
  local v = emu.getregister("ARM9 r0")
  local e, s = au32(v + 0x3894), au32(v + 0x3890)
  local words, names = {}, {}
  for k = 0, 0x68, 4 do words[#words + 1] = string.format("%X", au32(e + k)) end
  for n = 0, 4 do names[#names + 1] = cname(e + 0x38 + 8 * n) end
  aw("E", af(), string.format("%08X", v), string.format("%08X", s), string.format("%08X", e),
    table.concat(words, ","), table.concat(names, ","))
  P = v
end, 0x02128224, "ArcadeEndPanelComputeScore")

-- Les mots qui ont changé dans [base, base + size), décalages relatifs à `rel`.
local function diff(last, base, size, rel)
  local out = {}
  for k = 0, size - 4, 4 do
    local x = au32(base + k)
    if last[base + k] ~= x then
      last[base + k] = x
      out[#out + 1] = string.format("%X=%X", base + k - rel, x)
    end
  end
  return table.concat(out, ",")
end

event.onframeend(function()
  if P then
    local t = {}
    for k = 0x3840, 0x3864, 4 do t[#t + 1] = memory.read_s32_le(P + k, BUS) end
    aw("P", af(), table.concat(t, ";"))
    P = nil
  end
  -- S n'existe que pendant ArcadeModeRun (état du jeu 0xC).
  if S and au32(0x020CEC0C) == 0xC then
    local d = diff(s_last, S, 0x1BC, S)
    if d ~= "" then aw("S", af(), d) end
  end
  if V then
    local d = diff(v_last, V, 0x100, V)
    local d2 = diff(v_last, V + 0x3830, 0x40, V)
    if d2 ~= "" then d = (d ~= "" and d .. "," or "") .. d2 end
    if d ~= "" then aw("V", af(), d) end
  end
  local g = diff(g_last, GAME + 0x2EEC, 0x38, GAME)
  if g ~= "" then aw("G", af(), g) end
  alog:flush()
end)
