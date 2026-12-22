-- Phase 9, sous-étape 5 (EXP-054, relevé 1) : le vrai KO dans l'acide. ROM USA. Lancé par l'assistant.
--
-- Image : en vrai combat dans stage043 (fiche de stage001 réécrite au vol, adversaire TF_01, son
-- IA muette), notre Robo est posé au-dessus de l'acide 40 images après sa sortie du dé, puis
-- plus aucune touche. L'acide (3 058 de dégâts) le met KO d'un coup ; on filme jusqu'au verdict.
-- Place : là où le film des jambes de stage043 entre dans l'acide (image 5526), à y = 0.
--
-- Sortie : traces/launch_film_stage043_acide.log (lignes de launch_film.lua, scène « lave »),
-- et, dès que nos PV (S + 0x34) sont à 0 ou moins, une capture toutes les 20 images :
-- traces/acid_ko/<image>.png (256 × 384). Le dossier traces/acid_ko/ doit exister.
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/acid_ko.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local S = 0x021C0614
local SHOTS = "C:/hadron/traces/acid_ko/"

local ko_at, alive = nil, false
event.onframeend(function()
  local hp = memory.read_s32_le(S + 0x34, BUS)
  -- Les PV vus d'abord à 1 000 : avant le chargement du combat, la case peut valoir 0.
  if hp == 1000 then alive = true end
  if ko_at == nil and alive and hp <= 0 then
    ko_at = emu.framecount()
  end
  if ko_at ~= nil and not ACID_SOUND and (emu.framecount() - ko_at) % 20 == 0 then
    client.screenshot(SHOTS .. emu.framecount() .. ".png")
  end
end, "AcidShots")

LAUNCH_FILM_ARENAS = { "stage043" }
LAUNCH_FILM_SCENES = { "lave" }
LAUNCH_FILM_SUFFIX = "_acide"
-- ACID_SOUND (EXP-057, pas 2d5a, posé par sound_film.lua) : le même film avec les sons
-- (sound_hooks.lua), sans captures → traces/launch_film_stage043_acide_son.log.
if ACID_SOUND then
  LAUNCH_FILM_SOUND = true
  LAUNCH_FILM_SUFFIX = "_acide_son"
end
LAUNCH_FILM_MUTE = true
LAUNCH_FILM_PLACE = { -156460, 0, 317892 }
LAUNCH_FILM_FRAMES = 1300
dofile("C:/hadron/tools/bizhawk-lua/launch_film.lua")
