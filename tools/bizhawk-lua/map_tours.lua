-- Phase 12, reste 1 avant M6 (SaveLoadAllOnBoot) : l'image où commence chaque tour de la carte,
-- pour caler les tours du client sur les captures d'un film joué depuis l'allumage. ROM USA. Lancé
-- par l'assistant, avec une configuration de BizHawk à part.
--
-- Image : un métronome sur la carte ; à chaque tic (un tour du directeur de l'aventure), on note
-- l'image du film. Les captures, elles, viennent d'une autre course du même film (screens.lua).
--
-- Sortie, dans <HADRON_OUT>map_tours.log :
--   T;image du film      chaque entrée d'AdvDirectorMapLoadStates (0x02137604, ov003), en tête de
--                        la boucle d'AdvDirectorRun : un tour de la carte (comme map_film.lua)
-- Puis screens.lua (les touches de HADRON_KEYS ; HADRON_EVERY à 0 : aucune capture).
-- Lancement : rand_seed.lua avec HADRON_NEXT=map_tours.lua (voir crates/hadron-client/tests/reload_flow.rs).
local BUS = "ARM9 System Bus"
local out_dir = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local tours = assert(io.open(out_dir .. "map_tours.log", "w"))
local base = emu.framecount()

event.onmemoryexecute(function()
  tours:write("T;", emu.framecount() - base, "\n")
end, 0x02137604, "map_tour", BUS)

event.onframeend(function()
  tours:flush()
end)

dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
