-- Phase 12, étape 12.5, la survie : le relevé léger (règle du 2026-12-08 : ne relever que ce dont
-- on a besoin). ROM USA. Lancé par npc_one_hp.lua (HADRON_SCRIPT=surv_screens.lua, par
-- arcade_screens.sh avec HADRON_LIGHT=surv_screens.lua) après teleport.lua.
--
-- Image : seulement la sonde de la survie (surv_probe.lua : survive.log) et, avec
-- HADRON_SURVIVE_SHOTS=1, les captures de l'écran de l'escalier ; le reste du film est joué sans
-- carnet.
dofile("C:/hadron/tools/bizhawk-lua/surv_probe.lua")
-- HADRON_PROBE="image,image…" (images du film) : l'état 2D de ces images (probe2d.lua, dossiers
-- <HADRON_OUT>stairs_<image de l'émulateur>/ créés par arcade_screens.sh avec HADRON_SCENE=stairs),
-- ses guets posés seulement dans les fenêtres HADRON_WATCH="de-à,de-à" (images du film ; ouvrir
-- avant l'ouverture de l'écran).
if (os.getenv("HADRON_PROBE") or "") ~= "" then
  local base = emu.framecount()
  local at, windows = {}, {}
  for n in os.getenv("HADRON_PROBE"):gmatch("%d+") do at[#at + 1] = base + tonumber(n) end
  for a, b in (os.getenv("HADRON_WATCH") or ""):gmatch("(%d+)-(%d+)") do
    windows[#windows + 1] = { base + tonumber(a), base + tonumber(b) }
  end
  FILM_SCENE = "stairs"
  PROBE2D_AT = { stairs = at }
  PROBE2D_DIR = os.getenv("HADRON_OUT")
  PROBE2D_LIBRARY = true
  PROBE2D_WINDOWS = windows
  dofile("C:/hadron/tools/bizhawk-lua/probe2d.lua")
end
dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
