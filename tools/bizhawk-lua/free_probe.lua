-- Phase 12, étape 12.5, le combat libre de la borne (L1) : le carnet du mode (StartRequest11, état
-- du jeu 0x2F, UpperLoopB en demande 0xB). ROM USA. Chargé par npc_film.lua quand HADRON_FREE=1
-- (teleport_fight.sh).
--
-- Image : la borne de gauche de la salle d'arcade ouvre deux écrans avant le combat : le choix de
-- l'arène, puis « FREE BATTLE », où l'on règle le Robo adverse. On note, tour par tour, les mots
-- de leur état qui changent, l'arène choisie (et le générateur quand Random Select la tire), ce
-- que l'écran FREE BATTLE rend, le nom de la fiche d'IA, et ce que le mode rend à la sortie.
--
-- Sortie : <HADRON_OUT>free.log (images comptées depuis le chargement du script) :
--   A;image;S;nombre de cases             première image d'un écran du choix de l'arène (son pas,
--                                         ArenaSelectStep 0x0201A1A4, r0 = S)
--   AC;image;six noms                     les six cases de la page (PartInfo + 8), quand elles changent
--   AV;image;n=valeur,…                   les mots de S qui ont changé (0x04 à 0x34, 0x3A8,
--                                         0x9D88 ; décalages et valeurs hexa)
--   AT;image;générateur                   entrée d'ArenaSelectResolveName (0x02019F9C) : l'état du
--                                         générateur avant le tirage de Random Select
--   AN;image;nom;générateur               fin de cette image : le nom d'arène choisi (S + 0x9D78)
--   AX;image                              l'écran n'a plus tourné : S oublié
--   E;image;P                             première image d'un écran FREE BATTLE (son pas,
--                                         FreeBattleStep, ov003 0x0214D6D4, r0 = P) ; aussi après
--                                         chaque liste ouverte ou fermée (un chargement de plus
--                                         de quatre images : EX, puis E et tout l'état redit)
--   EV;image;n=valeur,…                   les mots de P qui ont changé (0x00 à 0x0C, 0x3F6C à
--                                         0x3FDC : fondu, appel différé, stylet, côté, curseur,
--                                         CPU, POW, RNG, OPR ; 0x9764 à 0x9790 : la liste)
--   EL;image;côté CPU;côté moi            les cinq noms de pièces de chaque équipement (P + 0x9444
--                                         et P + 0x95D4), quand ils changent
--   RN;image;générateur                   le générateur, quand il change pendant un des deux écrans
--   AP;image;tics;manette;stylet;état     chaque tour du choix de l'arène, à l'entrée de son pas :
--                                         FramesSinceLastTick, 16 mots de g_pad (hexa), 8 mots du
--                                         stylet et le couvercle, puis les mots de S (hexa) :
--                                         0x04 à 0x34, 0x188 à 0x194 (l'appel différé), 0x3A8 et
--                                         0x3AC, 0x4888 à 0x48AC (le fondu), 0x9D88 et 0x9D8C
--   EP;image;tics;manette;stylet;état     chaque tour de l'écran FREE BATTLE, de même ; les mots
--                                         de P : 0x00 à 0x0C, 0x3F6C à 0x3FDC, 0x9764 à 0x980C
--                                         (toute la liste des pièces, PartTabList)
--   S;image;r0;r1                         SoundCommonSePlay (0x0203609C), pendant un écran
--   X;image;tirage                        la valeur rendue par RandNext (0x0203FFB0), de même
--   EQ;image;neuf mots;mes pièces;celles du CPU
--                                         la demande à la sortie (FreeBattleCollectResult,
--                                         0x0214D4F0, r0 = la demande, résultat non nul), et les
--                                         noms de pièces que ses mots 2 et 3 désignent
--   EX;image                              l'écran n'a plus tourné : P oublié
--   R;image;demande;+0x38;+0x3C;+0x40     sortie d'UpperLoopShutdownWriteResult (0x02015B94)
--   G;image;argent;expérience             l'argent (+0x18) et l'expérience (+0x1C) de la partie,
--                                         quand ils changent

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local flog = assert(io.open(DIR .. "free.log", "w"), "dossier de sortie absent : " .. DIR)
local fbase = emu.framecount()
local function fw(...) flog:write(table.concat({ ... }, ";"), "\n") end
local function ff() return emu.framecount() - fbase end
local function fu32(a) return memory.read_u32_le(a, BUS) end
local function fs32(a) return memory.read_s32_le(a, BUS) end
local function fname(a, max)
  local t = {}
  for k = 0, (max or 15) do
    local b = memory.read_u8(a + k, BUS)
    if b < 0x20 or b > 0x7E then break end
    t[#t + 1] = string.char(b)
  end
  return table.concat(t)
end
-- Les chaînes imprimables d'au moins 4 caractères d'une zone (les noms de pièces d'un équipement).
local function fstrings(a, size)
  local out, cur = {}, {}
  for k = 0, size do
    local b = (k < size) and memory.read_u8(a + k, BUS) or 0
    if b >= 0x20 and b <= 0x7E then
      cur[#cur + 1] = string.char(b)
    else
      if #cur >= 4 then out[#out + 1] = table.concat(cur) end
      cur = {}
    end
  end
  return table.concat(out, ",")
end

-- Les noms des cinq pièces d'un équipement : la fiche de l'emplacement i est en + 0x40 + 0x38 × i
-- (LoadoutSlotGet), son nom en + 8, par un pointeur comme dans les cases du choix de l'arène.
local function loadout(a)
  local t = {}
  for i = 0, 4 do
    local at = fu32(a + 0x48 + 0x38 * i)
    t[#t + 1] = (at >= 0x02000000 and at < 0x02400000) and fname(at) or string.format("%X", at)
  end
  return table.concat(t, ",")
end

local GAME, RAND = 0x020CB4E8, 0x020C85B0
local r_last = nil
local S, s_frame, s_last, s_cells = nil, -100, {}, ""
local P, p_frame, p_last, p_parts = nil, -100, {}, ""
local named, g_last = false, ""
local p_request = nil

-- Un tour d'écran, noté à l'entrée de son pas (comme les lignes T, G et P du carnet du Garage,
-- garage_film.lua) : l'image, FramesSinceLastTick (0x020C85AC), les 16 mots de g_pad
-- (0x020C85F4, hexa), les deux relevés du stylet (TouchState, 0x020C85CC : 8 mots) et le
-- couvercle (bit 15 de 0x027FFFA8), puis les mots de l'état dans les plages données (hexa).
local function tour(tag, base, ranges)
  local t = { tag, ff(), fs32(0x020C85AC) }
  for k = 0, 15 do t[#t + 1] = string.format("%04X", memory.read_u16_le(0x020C85F4 + 2 * k, BUS)) end
  for k = 0, 7 do t[#t + 1] = memory.read_u16_le(0x020C85CC + 2 * k, BUS) end
  t[#t + 1] = (memory.read_u16_le(0x027FFFA8, BUS) >> 15) & 1
  for _, r in ipairs(ranges) do
    for k = r[1], r[2], 4 do t[#t + 1] = string.format("%X", fu32(base + k)) end
  end
  flog:write(table.concat(t, ";"), "\n")
end
local S_RANGES = { { 0x04, 0x34 }, { 0x188, 0x194 }, { 0x3A8, 0x3AC }, { 0x4888, 0x48AC }, { 0x9D88, 0x9D8C } }
local P_RANGES = { { 0x00, 0x0C }, { 0x3F6C, 0x3FDC }, { 0x9764, 0x980C } }

event.on_bus_exec(function()
  local s = emu.getregister("ARM9 r0")
  if S ~= s or ff() - s_frame > 4 then
    S, s_last, s_cells = s, {}, ""
    fw("A", ff(), string.format("%08X", S), fs32(S + 0x28))
  end
  s_frame = ff()
  tour("AP", S, S_RANGES)
end, 0x0201A1A4, "ArenaSelectStep")

-- Les sons des menus (SoundCommonSePlay, 0x0203609C : r0, r1) et les tirages rendus
-- (RandNextRetAt, 0x0203FFB0 : r0), pendant un des deux écrans seulement.
event.on_bus_exec(function()
  if S or P then fw("S", ff(), emu.getregister("ARM9 r0"), emu.getregister("ARM9 r1")) end
end, 0x0203609C, "FreeProbeSound")
event.on_bus_exec(function()
  if S or P then fw("X", ff(), emu.getregister("ARM9 r0")) end
end, 0x0203FFB0, "FreeProbeRand")

event.on_bus_exec(function()
  fw("AT", ff(), string.format("%08X", fu32(RAND)))
  named = true
end, 0x02019F9C, "ArenaSelectResolveName")

event.on_bus_exec(function()
  -- La même adresse appartient à un autre overlay hors de la carte : « stmdb sp!, {r4, lr} ».
  if fu32(0x0214D6D4) ~= 0xE92D4010 then return end
  local p = emu.getregister("ARM9 r0")
  if P ~= p or ff() - p_frame > 4 then
    P, p_last, p_parts = p, {}, ""
    fw("E", ff(), string.format("%08X", P))
  end
  p_frame = ff()
  tour("EP", P, P_RANGES)
end, 0x0214D6D4, "FreeBattleStep")

event.on_bus_exec(function()
  -- (« stmdb sp!, {r3, r4, r5, lr} » ou autre : on ne garde que l'appel fait pendant l'écran.)
  if not P or ff() - p_frame > 4 then return end
  local q, p = emu.getregister("ARM9 r0"), emu.getregister("ARM9 r1")
  if p ~= P or fs32(P + 8) == 0 then return end
  -- La demande est remplie par cette fonction : on la relit à la fin de l'image.
  p_request = q
end, 0x0214D4F0, "FreeBattleCollectResult")

-- L'IA vise le canon pendant l'ouverture du combat (AiLauncherAimPad, ov002 0x021086E0 : r1 le
-- cerveau, r2 le gestionnaire des dés) :
--   AI;image;durée du canon (+0x450);minuteur (+0x44A);case gardée (cerveau + 0x6C0);tours
--     gardés (+0x6C4);générateur
event.on_bus_exec(function()
  -- (« stmdb sp!, {r4 à r9, lr} » : l'overlay du combat est bien chargé à cette adresse.)
  if fu32(0x021086E0) ~= 0xE92D43F0 then return end
  local b, l = emu.getregister("ARM9 r1"), emu.getregister("ARM9 r2")
  fw("AI", ff(), memory.read_u16_le(l + 0x450, BUS), memory.read_u16_le(l + 0x44A, BUS),
    fs32(b + 0x6C0), fs32(b + 0x6C4), string.format("%08X", fu32(RAND)))
end, 0x021086E0, "FreeProbeAiAim")

-- La sortie d'UpperLoopShutdownWriteResult (0x02015B94, r4 = L) : la demande est sur la pile de
-- GameFlowLoop, lue ici même (à la fin de l'image elle est déjà réemployée).
event.on_bus_exec(function()
  local l = emu.getregister("ARM9 r4")
  local a = fu32(l)
  if fs32(a) ~= 0xB then return end
  fw("R", ff(), fs32(a), fs32(a + 0x38), fs32(a + 0x3C), fs32(a + 0x40))
end, 0x02015B94, "UpperLoopShutdownWriteResult")

local function changed(base, last, out, from, to)
  for k = from, to, 4 do
    local x = fu32(base + k)
    if last[k] ~= x then
      last[k] = x
      out[#out + 1] = string.format("%X=%X", k, x)
    end
  end
end

event.onframeend(function()
  if S then
    -- (Un tour dure deux images, FrameEnd(2) : l'écran n'est oublié qu'après quatre images sans pas.)
    if ff() - s_frame > 4 then
      fw("AX", ff())
      S = nil
    else
      local cells = {}
      -- (PartInfo + 8 : le nom de la pièce, par un pointeur [HYPOTHÈSE] : lu en place, il ne
      -- donnait rien dans les relevés du 2026-12-08.)
      for k = 0, 5 do
        local at = fu32(S + 0x38 + 0x38 * k + 8)
        cells[#cells + 1] = (at >= 0x02000000 and at < 0x02400000) and fname(at) or string.format("%X", at)
      end
      cells = table.concat(cells, ",")
      if cells ~= s_cells then
        s_cells = cells
        fw("AC", ff(), cells)
      end
      local out = {}
      changed(S, s_last, out, 0x04, 0x34)
      changed(S, s_last, out, 0x3A8, 0x3A8)
      changed(S, s_last, out, 0x9D88, 0x9D88)
      if #out > 0 then fw("AV", ff(), table.concat(out, ",")) end
      if named then fw("AN", ff(), fname(S + 0x9D78), string.format("%08X", fu32(RAND))) end
      -- Le résultat posé (+0x10), l'écran rend sa mémoire : on l'oublie avant de lire du vide.
      if fs32(S + 0x10) ~= 0 then
        fw("AX", ff())
        S = nil
      end
    end
  end
  named = false
  if P then
    if ff() - p_frame > 4 then
      fw("EX", ff())
      P = nil
    else
      local out = {}
      changed(P, p_last, out, 0x00, 0x0C)
      changed(P, p_last, out, 0x3F6C, 0x3FDC)
      changed(P, p_last, out, 0x9764, 0x9790)
      if #out > 0 then fw("EV", ff(), table.concat(out, ",")) end
      local parts = loadout(P + 0x9444) .. ";" .. loadout(P + 0x95D4)
      if parts ~= p_parts then
        p_parts = parts
        fw("EL", ff(), parts)
      end
      if p_request then
        local t = {}
        for k = 0, 8 do t[#t + 1] = string.format("%X", fu32(p_request + 4 * k)) end
        -- Les noms des pièces que l'écran rend : ceux de mon Robo (mot 2) et du CPU (mot 3).
        fw("EQ", ff(), table.concat(t, ","), fstrings(fu32(p_request + 8), 0x60),
          fstrings(fu32(p_request + 12), 0x60))
        -- La demande remplie, l'écran rend sa mémoire : on l'oublie avant de lire du vide.
        fw("EX", ff())
        P = nil
      end
    end
  end
  p_request = nil
  -- Le générateur, quand il change pendant un des deux écrans (Random Select, le tirage L + A).
  if S or P then
    local r = fu32(RAND)
    if r ~= r_last then
      r_last = r
      fw("RN", ff(), string.format("%08X", r))
    end
  else
    r_last = nil
  end
  local g = fs32(GAME + 0x18) .. ";" .. fs32(GAME + 0x1C)
  if g ~= g_last then
    g_last = g
    fw("G", ff(), g)
  end
  flog:flush()
end)
