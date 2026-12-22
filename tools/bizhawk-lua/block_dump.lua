-- Phase 11, étape 11.4 (EXP-070, retours du développeur, point 1) : ce que le jeu écrit dans la
-- partie autour d'un combat. ROM USA. Lancé par l'assistant, avec une configuration de BizHawk à part.
--
-- Image : on photographie le carnet de la partie à intervalles réguliers pendant tout le film ;
-- en comparant les photos d'avant et d'après un combat, on voit chaque octet que le jeu a changé.
--
-- En vrai : toutes les HADRON_DUMP_EVERY images du film (250 par défaut) et à sa dernière image
-- (HADRON_FRAMES − 1), en fin d'image, les deux blocs en mémoire, en hexadécimal :
--   D;image du film;game;0x56B8 octets   le bloc de partie (0x020CB4E8)
--   D;image du film;e600;0xCD4 octets    le bloc E600, les fiches de joueur (0x020CA814)
-- dans <HADRON_OUT>blocks.log. Puis le script HADRON_NEXT (npc_film.lua par défaut ; npc_one_hp.lua
-- pour la défaite, qui lit lui-même HADRON_SCRIPT).

local BUS = "ARM9 System Bus"
local out_dir = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local log = assert(io.open(out_dir .. "blocks.log", "w"))
local every = tonumber(os.getenv("HADRON_DUMP_EVERY") or "250")
-- HADRON_BASE et HADRON_FIRST : un morceau d'un long film (EXP-073) ; les images gardent les
-- numéros du film entier.
local base = tonumber(os.getenv("HADRON_BASE") or "") or emu.framecount()
local last = tonumber(os.getenv("HADRON_FIRST") or "1") + tonumber(os.getenv("HADRON_FRAMES") or "0") - 2

local function dump(frame, name, addr, size)
  local t = {}
  for k = 0, size - 1 do t[#t + 1] = string.format("%02X", memory.read_u8(addr + k, BUS)) end
  log:write("D;", frame, ";", name, ";", table.concat(t), "\n")
end

event.onframeend(function()
  local frame = emu.framecount() - base
  if frame % every == 0 or frame == last then
    dump(frame, "game", 0x020CB4E8, 0x56B8)
    dump(frame, "e600", 0x020CA814, 0xCD4)
    log:flush()
  end
end)

-- BLOCK_DUMP_NEXT : posé par teleport_releve.lua, où HADRON_NEXT est déjà pris par teleport.lua.
dofile("C:/hadron/tools/bizhawk-lua/" .. (BLOCK_DUMP_NEXT or os.getenv("HADRON_NEXT") or "npc_film.lua"))
