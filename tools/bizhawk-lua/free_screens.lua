-- Phase 12, étape 12.5, le combat libre de la borne (L2) : le relevé léger (règle du 2026-12-08 :
-- ne relever que ce dont on a besoin). ROM USA. Lancé par npc_one_hp.lua
-- (HADRON_SCRIPT=free_screens.lua, par arcade_screens.sh avec HADRON_LIGHT=free_screens.lua)
-- après teleport.lua.
--
-- Image : seulement la sonde du combat libre (free_probe.lua : free.log, un tour d'écran par
-- ligne) ; le reste du film est joué sans carnet, et sans capture avec HADRON_EVERY=0.
--   HADRON_LIGHT=free_screens.lua HADRON_EVERY=0 HADRON_ONE_HP=none \
--     sh tools/bizhawk-lua/arcade_screens.sh free_custom 10 35
dofile("C:/hadron/tools/bizhawk-lua/free_probe.lua")
-- HADRON_PROBE="image,image…" (images du film) : l'état 2D de ces images (probe2d.lua, dossiers
-- <HADRON_OUT>free_<image de l'émulateur>/ créés par arcade_screens.sh avec HADRON_SCENE=free),
-- ses guets posés seulement dans les fenêtres HADRON_WATCH="de-à,de-à" (images du film ; ouvrir
-- avant l'ouverture de l'écran). Avec HADRON_SUB=probe2d, pour garder le carnet de min/.
if (os.getenv("HADRON_PROBE") or "") ~= "" then
  local base = emu.framecount()
  local at, windows = {}, {}
  for n in os.getenv("HADRON_PROBE"):gmatch("%d+") do at[#at + 1] = base + tonumber(n) end
  for a, b in (os.getenv("HADRON_WATCH") or ""):gmatch("(%d+)-(%d+)") do
    windows[#windows + 1] = { base + tonumber(a), base + tonumber(b) }
  end
  FILM_SCENE = "free"
  PROBE2D_AT = { free = at }
  PROBE2D_DIR = os.getenv("HADRON_OUT")
  PROBE2D_LIBRARY = true
  PROBE2D_WINDOWS = windows
  dofile("C:/hadron/tools/bizhawk-lua/probe2d.lua")
end
dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
