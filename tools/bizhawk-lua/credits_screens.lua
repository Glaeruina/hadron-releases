-- Phase 12, étape 12.6, partie G3 (EXP-073) : les états 2D du générique de fin, pour son dessin.
-- ROM USA. Lancé par l'assistant (teleport_movie.sh, HADRON_MOVIE_SCRIPT=credits_screens.lua) après
-- teleport.lua et npc_one_hp.lua, sur le film du pilote (credits19).
--
-- Image : le même film rejoué, et à quelques images choisies une photo de tout ce que les deux
-- moteurs 2D ont sous la main (registres, palettes, tuiles, OAM) : probe2d.lua.
--
-- HADRON_PROBE="image,image…" (images du film, comptées comme celles de screens.lua) : les
-- dossiers <HADRON_OUT><scène>_<image de l'émulateur>/ (créés par teleport_movie.sh ; la scène :
-- HADRON_SCENE, credits par défaut ; tobe pour l'écran « à suivre ») ; guets
-- des registres posés seulement dans HADRON_WATCH="de-à,de-à" (images du film).
local base = emu.framecount()
local at, windows = {}, {}
for n in (os.getenv("HADRON_PROBE") or ""):gmatch("%d+") do at[#at + 1] = base + tonumber(n) end
for a, b in (os.getenv("HADRON_WATCH") or ""):gmatch("(%d+)-(%d+)") do
  windows[#windows + 1] = { base + tonumber(a), base + tonumber(b) }
end
FILM_SCENE = os.getenv("HADRON_SCENE") or "credits"
PROBE2D_AT = { [FILM_SCENE] = at }
PROBE2D_DIR = os.getenv("HADRON_OUT")
PROBE2D_LIBRARY = true
PROBE2D_WINDOWS = windows
dofile("C:/hadron/tools/bizhawk-lua/probe2d.lua")
dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
