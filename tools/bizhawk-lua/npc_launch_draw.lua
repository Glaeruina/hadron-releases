-- Phase 11, étape 11.4 (EXP-070, cliquet de la boucle entière, 2026-12-02) : ce que la puce 3D
-- dessine pendant le lancement du premier combat du film de la défaite (notre Robo trop clair
-- dans le dé). ROM USA. Lancé par l'assistant avec une configuration de BizHawk à part.
--
-- Image : comme cube_draw.lua, mais sur le film du combat libre : à la fin de quelques images
-- choisies, on arrête l'émulateur et gpu3d_read.py (mode serveur) recopie la liste de polygones
-- que la puce va dessiner. Puis le script HADRON_NEXT (npc_one_hp.lua par défaut, qui lit
-- lui-même HADRON_SCRIPT) joue le film.
--
-- Sortie : <HADRON_OUT>npc_launch_draw.log
--   #;relevé;image du film;image de l'émulateur   puis les lignes de Python (F, L, Y, W, R, V)
-- Mémoire vidéo : <HADRON_OUT>vram/ ; erreurs de Python : <HADRON_OUT>npc_launch_draw.err.
-- Variables : HADRON_OUT (dossier existant), HADRON_DRAW_AT (images du film, séparées par des
-- virgules), plus celles de npc_one_hp.lua et de npc_film.lua.
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local LOG = DIR .. "npc_launch_draw.log"
local ERR = DIR .. "npc_launch_draw.err"
local VRAM = DIR .. "vram"

GPU3D_SERVER = "C:/hadron/traces/bizhawk/gpu3d_npc"
-- HADRON_GPU3D_MATCH : un autre mot de la ligne de commande de BizHawk (lancé par
-- story_shots.sh, le script est npc_one_hp.lua : le dossier de sortie, par exemple).
GPU3D_MATCH = os.getenv("HADRON_GPU3D_MATCH") or "npc_launch_draw"
dofile("C:/hadron/tools/bizhawk-lua/gpu3d.lua")

local base = emu.framecount()
local at = {}
-- Repris depuis une sauvegarde (HADRON_FIRST, screens.lua) : la première image jouée est `first`.
local first = tonumber(os.getenv("HADRON_FIRST") or "1")
for n in (os.getenv("HADRON_DRAW_AT") or ""):gmatch("%d+") do at[base + tonumber(n) - first + 1] = tonumber(n) end

local function write(...)
  local f = assert(io.open(LOG, "a"))
  f:write(table.concat({ ... }, ";"), "\n")
  f:close()
end

event.onframeend(function()
  local n = emu.framecount()
  local film = at[n]
  if film then
    at[n] = nil
    write("#", "relevé", film, n)
    if not gpu3d_read("full", LOG, film, ERR, VRAM) then write("#", "erreur Python", film) end
  end
end)

-- HADRON_DRAW_NEXT : la suite quand HADRON_NEXT désigne ce script même (lancé par teleport.lua).
dofile("C:/hadron/tools/bizhawk-lua/"
  .. (os.getenv("HADRON_DRAW_NEXT") or os.getenv("HADRON_NEXT") or "npc_one_hp.lua"))
