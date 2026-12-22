-- Phase 12, étape 12.5, l'arcade : le relevé léger des écrans de l'arcade (2026-12-08, demande du
-- développeur : ne relever que ce dont on a besoin). ROM USA. Lancé par npc_one_hp.lua
-- (HADRON_SCRIPT=arcade_screens.lua) après teleport.lua.
--
-- Image : seulement la sonde de l'arcade (arcade_probe.lua : arcade.log) et les captures de ses
-- écrans (HADRON_ARCADE_SHOTS=1, screens.lua) ; aucun autre carnet, aucun guet de plus : le reste
-- du film se joue presque à la vitesse du jeu seul.
dofile("C:/hadron/tools/bizhawk-lua/arcade_probe.lua")
-- HADRON_PROBE="image,image…" (images du film) : l'état 2D de ces images (probe2d.lua, dossiers
-- <HADRON_OUT>arcade_<image de l'émulateur>/ à créer avant), ses guets posés seulement dans les
-- fenêtres HADRON_WATCH="de-à,de-à" (images du film ; ouvrir avant l'ouverture de l'écran).
if (os.getenv("HADRON_PROBE") or "") ~= "" then
  local base = emu.framecount()
  local at, windows = {}, {}
  for n in os.getenv("HADRON_PROBE"):gmatch("%d+") do at[#at + 1] = base + tonumber(n) end
  for a, b in (os.getenv("HADRON_WATCH") or ""):gmatch("(%d+)-(%d+)") do
    windows[#windows + 1] = { base + tonumber(a), base + tonumber(b) }
  end
  FILM_SCENE = "arcade"
  PROBE2D_AT = { arcade = at }
  PROBE2D_DIR = os.getenv("HADRON_OUT")
  PROBE2D_LIBRARY = true
  PROBE2D_WINDOWS = windows
  dofile("C:/hadron/tools/bizhawk-lua/probe2d.lua")
end
dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
