-- Phase 11, étape 11.2, partie c2 (EXP-066, H-058) : quel compteur de saleté va à quelle
-- texture du Robo « hi » de la scène de fin. ROM USA. Lancé par l'assistant, après avoir mis à
-- l'abri la sauvegarde du développeur (README, point 12).
--
-- Image : end_draw.lua (victoire parfaite depuis vrai-combat-deploye.State), mais juste après le
-- chargement de l'état on salit nos pièces dans la sauvegarde en mémoire, chaque compteur à un
-- niveau différent. La scène de fin choisit ses textures d'après ces niveaux : notre client,
-- salé pareil, doit dessiner les mêmes.
--
-- Niveaux posés (compteur au milieu de son palier : 1 000, 5 000, 10 000, 20 000 pour les
-- niveaux 1 à 4 ; paliers 3 600, 7 500, 15 000 de cmn001) :
--   corps SP_07 (0x020CB768) : 2, 3, 4, 1, 4, 2, 3 (moyenne entière 2) ;
--   pistolet gun001 (0x020CBCCC) 3, bombe bomb001 (0x020CBDB0) 4, pod pod001 (0x020CBE90) 2 ;
--   jambes leg001 (0x020CBF48) : 2, 4 (moyenne 3).
-- Les cases sont celles des pièces de départ (rang du catalogue, EXP-066), équipées dans l'état.
--
-- Sortie : traces/end_dirt/ (comme end_draw.lua : end_draw.log, end_draw_film.log, vram/,
-- captures), plus la ligne « #;salissure;… » après le chargement.
-- Le dossier traces/end_dirt/ doit exister.
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/end_dirt.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local COUNTER = { 1000, 5000, 10000, 20000 }
local BODY = { 2, 3, 4, 1, 4, 2, 3 }
local SINGLE = { { 0x020CBCCC, 3 }, { 0x020CBDB0, 4 }, { 0x020CBE90, 2 } }
local LEGS = { 2, 4 }

local function soil()
  local body = 0x020CB768
  local sum = 0
  for k, level in ipairs(BODY) do
    memory.write_u16_le(body + 2 * k, COUNTER[level], BUS)
    memory.write_u8(body + 0x0F + k, level, BUS)
    sum = sum + level
  end
  memory.write_u8(body + 0x17, sum // 7, BUS)
  for _, part in ipairs(SINGLE) do
    local at, level = part[1], part[2]
    memory.write_u16_le(at, COUNTER[level], BUS)
    memory.write_u8(at + 2, level, BUS)
    memory.write_u8(at + 3, level, BUS)
  end
  local legs = 0x020CBF48
  for k, level in ipairs(LEGS) do
    memory.write_u16_le(legs + 2 * (k - 1), COUNTER[level], BUS)
    memory.write_u8(legs + 3 + k, level, BUS)
  end
  memory.write_u8(legs + 6, (LEGS[1] + LEGS[2]) // 2, BUS)
end

END_DRAW_DIR = "end_dirt"
END_DRAW_SCENES = { { name = "parfaite", foe_hp = 1, our_hp = nil, mute = true } }
END_DRAW_AFTER_LOAD = function(scene)
  soil()
  local f = assert(io.open("C:/hadron/traces/end_dirt/end_draw.log", "a"))
  f:write("#;salissure;", scene, ";", emu.framecount(), "\n")
  f:close()
end
dofile("C:/hadron/tools/bizhawk-lua/end_draw.lua")
