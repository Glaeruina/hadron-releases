-- Phase 11, étape 11.4 (EXP-070, restes, 2026-12-02) : la fiche Story après un combat, dans les
-- cas que les films n'ont jamais montrés : une égalité de classes de corps, un gun favori plus
-- joué que celui qu'on porte, une pièce portée jamais utilisée. ROM USA. Lancé par l'assistant avec une
-- configuration de BizHawk à part, sur le film de la victoire (npc_win.keys).
--
-- Image : avant le combat, on réécrit quelques nombres de la fiche dans la mémoire de la console
-- (comme si le joueur avait déjà beaucoup joué d'autres pièces) ; le combat fait ensuite son
-- calcul, et block_dump.lua photographie la partie avant et après.
--
-- En vrai : à l'image 10 du film, dans le bloc de partie (0x020CB4E8), fiche Story S = + 0x5438 :
--   corps n° 7 (classe 1) : 6 usages (S + 6 + 2 × 7) ; favori et dernière classe de corps = 1
--     (S + 0x26C, S + 0x274) ; le corps porté (n° 4, classe 0, 5 usages) en aura 6 : égalité ;
--   gun n° 25 (classe 2) : 7 usages (S + 0x7A + 2 × 25) ; favori et dernière classe de gun = 2
--     (S + 0x270, S + 0x278) ; la classe 1 (guns 18, porté, et 21) en aura 6 ;
--   bombe n° 20 (portée) : 0 usage (S + 0xF8 + 2 × 20), bit 4 effacé dans la table des pièces
--     (+ 0xE4 + 0x79 + 20).
-- Puis block_dump.lua (photos toutes les 250 images : la première, à l'image 250, est modifiée),
-- qui enchaîne npc_film.lua. Variables : celles de block_dump.lua et de npc_film.lua.
local BUS = "ARM9 System Bus"
local GAME = 0x020CB4E8
local S = GAME + 0x5438
local base = emu.framecount()
local done = false

event.onframeend(function()
  if done or emu.framecount() - base < 10 then return end
  done = true
  memory.write_s16_le(S + 6 + 2 * 7, 6, BUS)
  memory.write_s32_le(S + 0x26C, 1, BUS)
  memory.write_s32_le(S + 0x274, 1, BUS)
  memory.write_s16_le(S + 0x7A + 2 * 25, 7, BUS)
  memory.write_s32_le(S + 0x270, 2, BUS)
  memory.write_s32_le(S + 0x278, 2, BUS)
  memory.write_s16_le(S + 0xF8 + 2 * 20, 0, BUS)
  local flag = GAME + 0xE4 + 0x79 + 20
  memory.write_u8(flag, memory.read_u8(flag, BUS) & 0xFB, BUS)
end)

dofile("C:/hadron/tools/bizhawk-lua/block_dump.lua")
