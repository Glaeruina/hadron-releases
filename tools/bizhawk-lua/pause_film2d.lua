-- Phase 11, menu de pause, partie c (EXP-064) : le film « pause » (ai_launch.lua, scène pause
-- de launch_film.lua) relevé de nouveau, avec l'état 2D complet du jeu (probe2d.lua) aux images
-- choisies des quatre pauses, et les horloges des animations du menu (cell2) à chaque dessin
-- du HUD. Le client rejoue ce film et compare sa mémoire 2D à ces relevés.
-- ROM USA. Lancé par l'assistant, avec HADRON_COMBAT=1 HADRON_SCENE=pause.
--
-- Sortie : traces/pause_film2d/
--   launch_film_stage001_ai_pause.log   le film (identique à traces/, lignes de la sonde à part)
--   probe2d.log, pause_<N>/             la sonde (dossiers à créer avant)
--   anims.log                           I;image (HudInit) ; H;image;puis pour les objets 0 à 6
--                                       de [Hud + 0x5F8] : page (+0);allumé (+8);temps (+0xC)
-- Lancement :
--   HADRON_COMBAT=1 HADRON_SCENE=pause "C:/Emulators/BizHawk/EmuHawk.exe" --fullscreen "--lua=C:/hadron/tools/bizhawk-lua/pause_film2d.lua" "C:/hadron/rom/cra-usa.nds"

local DIR = "C:/hadron/traces/pause_film2d/"
local BUS = "ARM9 System Bus"

-- Les images relevées : ouverture et fermeture de chaque pause image par image, quelques
-- images du menu ouvert, le départ.
local at = {}
local function span(a, b, step)
  for n = a, b, step or 1 do at[#at + 1] = n end
end
span(4484, 4502)
span(4510, 4530, 10)
span(4532, 4552)
span(4706, 4722)
span(4730, 4800, 6)
span(4804, 4822)
span(4946, 4962)
span(4966, 5126, 4)
span(5128, 5134)
span(5266, 5282)
span(5286, 5420, 4)
PAUSE_FILM2D_AT = at

PROBE2D_AT = { pause = at }
PROBE2D_DIR = DIR
PROBE2D_LIBRARY = true
dofile("C:/hadron/tools/bizhawk-lua/probe2d.lua")

local anims = assert(io.open(DIR .. "anims.log", "w"))
event.on_bus_exec(function()
  anims:write("I;", emu.framecount(), "\n")
end, 0x02101214, "HudInitWatch")
event.on_bus_exec(function()
  local h = emu.getregister("ARM9 r0")
  if h < 0x02000000 or h >= 0x02400000 then return end
  local base = memory.read_u32_le(h + 0x5F8, BUS)
  if base < 0x02000000 or base >= 0x02400000 then return end
  local parts = { "H", emu.framecount() }
  for i = 0, 6 do
    local o = base + i * 0x54
    parts[#parts + 1] = memory.read_u32_le(o, BUS)
    parts[#parts + 1] = memory.read_u32_le(o + 8, BUS)
    parts[#parts + 1] = memory.read_s32_le(o + 0xC, BUS)
  end
  anims:write(table.concat(parts, ";"), "\n")
end, 0x02100744, "HudDrawWatch")

LAUNCH_FILM_OUT = "pause_film2d/launch_film_stage001_ai_pause.log"
dofile("C:/hadron/tools/bizhawk-lua/ai_launch.lua")
