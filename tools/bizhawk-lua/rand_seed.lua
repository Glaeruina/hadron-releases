-- Phase 11, étape 11.4 (EXP-070, cliquet de la boucle entière, 2026-12-02) : qui sème le
-- générateur commun (g_rand, 0x020C85B0) autour du combat libre. ROM USA. Lancé par l'assistant avec
-- une configuration de BizHawk à part.
--
-- Image : on regarde qui remet le compteur du générateur à une nouvelle valeur, et ce que vaut ce
-- compteur à chaque image.
--
-- En vrai, dans <HADRON_OUT>rand_seed.log :
--   S;image du film;graine (r0, hexa);appelant (lr, hexa)   chaque entrée de RandSeed (0x0203FFC8)
--   G;image du film;état (hexa)                              g_rand en fin d'image, s'il a changé
-- Puis le script HADRON_NEXT (npc_one_hp.lua par défaut, qui lit lui-même HADRON_SCRIPT).
local BUS = "ARM9 System Bus"
local out_dir = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local log = assert(io.open(out_dir .. "rand_seed.log", "w"))
local base = emu.framecount()
local last

event.onmemoryexecute(function()
  log:write("S;", emu.framecount() - base, ";",
    string.format("%08X", emu.getregister("ARM9 r0")), ";",
    string.format("%08X", emu.getregister("ARM9 r14")), "\n")
end, 0x0203FFC8, "rand_seed", BUS)

event.onframeend(function()
  local s = memory.read_u32_le(0x020C85B0, BUS)
  if s ~= last then
    log:write("G;", emu.framecount() - base, ";", string.format("%08X", s), "\n")
    last = s
  end
  log:flush()
end)

-- HADRON_SEED_NEXT (12.5, M4) : la suite quand HADRON_NEXT désigne ce script même (lancé par
-- teleport.lua, teleport_seed.sh).
dofile("C:/hadron/tools/bizhawk-lua/"
  .. (os.getenv("HADRON_SEED_NEXT") or os.getenv("HADRON_NEXT") or "npc_one_hp.lua"))
