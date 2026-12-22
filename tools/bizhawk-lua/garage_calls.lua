-- Phase 11, étape 11.3, Garage, G2 partie d (EXP-067) : qui fait avancer le texte du haut et les
-- animations de cellules, à chaque tour, pendant une liste de Customize. But : expliquer les
-- 7 écarts « une frappe / une image d'avance après un corps essayé » (GaragePanel::frame,
-- garage_cus_oam.rs). ROM USA. Lancé par l'assistant avec une configuration de BizHawk à part.
--
-- Image : on pose une sonnette à l'entrée des deux fonctions qui font un pas (le texte, les
-- animations) ; chaque fois qu'elle sonne, on note le tour en cours et l'adresse de retour
-- (lr), c'est-à-dire qui a demandé le pas. Rejoue les mêmes touches que garage_film.lua.
--
-- Sortie (<HADRON_OUT>, dossier à créer avant) : screens.log (screens.lua, sans photos) et
-- calls.log :
--   #;départ;image de l'émulateur;déblocage
--   V;image                         entrée de GarageSceneRun (0x020E9588)
--   T;image;FramesSinceLastTick     entrée de GarageFrameUpdateLogic (0x0210A8F0) : un tour
--   U;image;lr                      TextUpperUpdate (0x02062A78)
--   A;image;r0;r1;lr                AnimCellStep (0x0209E940) : l'animation, la vitesse, l'appelant
--   R;image                         fin d'image (0x0204004C, dans FrameEnd)
--   E;image                         GarageSceneShutdown (0x0204DE7C)
--   W;image;VCOUNT                  l'échange des tampons 3D (écriture de 0x04000540, G2 d6)
-- Lancement : comme garage_film.lua (HADRON_OUT, HADRON_FRAMES, HADRON_KEYS, [HADRON_UNLOCK=1]),
-- avec --lua=…/garage_calls.lua et HADRON_EVERY=0.

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local unlock = os.getenv("HADRON_UNLOCK") == "1"
local base = emu.framecount()

local log = assert(io.open(DIR .. "calls.log", "w"))
log:write("#;départ;", base, ";déblocage;", unlock and 1 or 0, "\n")

-- Le même déblocage que garage_film.lua (table des pièces possédées du mode histoire).
local OWNED = 0x020CB5CC
local GENRES = { { 0, 58 }, { 0x3A, 63 }, { 0x79, 53 }, { 0xAE, 56 }, { 0xE6, 27 }, { 0x101, 49 } }
if unlock then
  for _, g in ipairs(GENRES) do
    for k = 0, g[2] - 1 do
      local a = OWNED + g[1] + k
      local v = memory.read_u8(a, BUS)
      if v ~= 0 then memory.write_u8(a, v | 0x0F, BUS) end
    end
  end
end

local function f() return emu.framecount() - base end
local function hex(r) return string.format("%08X", emu.getregister(r)) end

local inside = false
event.on_bus_exec(function()
  inside = true
  log:write("V;", f(), "\n")
end, 0x020E9588, "GarageCallsRun")
event.on_bus_exec(function()
  log:write("T;", f(), ";", memory.read_s32_le(0x020C85AC, BUS), "\n")
end, 0x0210A8F0, "GarageCallsTour")
event.on_bus_exec(function()
  if inside then log:write("U;", f(), ";", hex("ARM9 r14"), "\n") end
end, 0x02062A78, "GarageCallsText")
event.on_bus_exec(function()
  if inside then
    log:write("A;", f(), ";", hex("ARM9 r0"), ";", hex("ARM9 r1"), ";", hex("ARM9 r14"), "\n")
  end
end, 0x0209E940, "GarageCallsAnim")
event.on_bus_exec(function()
  if inside then log:write("R;", f(), "\n") end
end, 0x0204004C, "GarageCallsFrameEnd")
-- G2 d6 : l'échange des tampons 3D et sa ligne de balayage (l'écriture de SWAP_BUFFERS,
-- 0x04000540, comme battle_data_film.lua) : W;image;VCOUNT (0x04000006).
event.on_bus_write(function()
  if inside then log:write("W;", f(), ";", memory.read_u16_le(0x04000006, BUS), "\n") end
end, 0x04000540, "GarageCallsSwap")
event.on_bus_exec(function()
  inside = false
  log:write("E;", f(), "\n")
end, 0x0204DE7C, "GarageCallsEnd")

local exit = client.exit
client.exit = function()
  log:close()
  exit()
end

dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
