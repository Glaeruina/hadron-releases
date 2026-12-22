-- Phase 9, sous-étapes 3 + 4, palier C (EXP-040) : le HUD pendant des coups reçus. Lancé par
-- L'assistant. Aucun appel externe : tout est lu par le bus de l'ARM9.
--
-- Image : le film de la réaction (react_film.lua : notre Robo tire, l'adversaire, IA muette,
-- sursaute, tombe, se relève) est rejoué une fois ; à chaque pas, on note l'ardoise des coups
-- (l'objet combo) des deux Robos, et à chaque image, les autocollants du HUD du haut (l'OAM).
-- Notre client rejoue le même film et doit retrouver les mêmes ardoises et la même OAM
-- (hadron-client/tests/hud_film.rs).
--
-- Film : film_play.lua sur traces/react_film.log, options FILM_PLACE, FILM_MUTE,
-- FILM_QUIET_BEFORE (comme film_react.lua) et FILM_CHECK (un seul passage, puis BizHawk se
-- ferme). Deux lectures de plus :
--   W;image;robot;mots      à l'entrée d'UpdateRobo (0x020F5050, comme les lignes R) : l'objet
--                           combo S + 0x39D0, 10 mots (0x28 octets, hex, petit-boutiste) ;
--                           robot 1 = notre Robo (S), 2 = l'adversaire (S₂) ;
--   O;image;octets          à la fin de l'image : les cases 40 à 125 de l'OAM du haut
--                           (0x07000140, 688 octets, hex) ; seulement quand elles changent ;
--   B;image;octets          de même, les cases 4 à 66 de l'OAM du bas (0x07000420, 504 octets) ;
--   #;film;première image
-- Sortie : traces/hud_probe.log (le journal R/X de FILM_CHECK : traces/hud_probe_check.log).
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/hud_probe.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local S, S2 = 0x021C0248, 0x021C3D14
local COMBO = 0x39D0
local OAM_HUD = 0x07000000 + 40 * 8
local OAM_LEN = 86 * 8
-- L'OAM du bas : les cases 4 à 66 (0x07000420, 504 octets).
local OAM_LOW = 0x07000400 + 4 * 8
local OAM_LOW_LEN = 63 * 8
local out = assert(io.open("C:/hadron/traces/hud_probe.log", "w"))
-- Le film commence à la première lecture notée de react_film.log (lignes K) : avant, rien.
local FIRST = 4433
out:write("#;film;", FIRST, "\n")

local function hex_bytes(addr, len)
  local bytes = memory.read_bytes_as_array(addr, len, BUS)
  local t = {}
  for i = 1, #bytes do t[i] = string.format("%02X", bytes[i]) end
  return table.concat(t)
end

event.on_bus_exec(function()
  if emu.framecount() < FIRST - 2 then return end
  local s = emu.getregister("ARM9 r0")
  local who = (s == S and 1) or (s == S2 and 2) or nil
  if who == nil then return end
  out:write("W;", emu.framecount(), ";", who, ";", hex_bytes(s + COMBO, 0x28), "\n")
end, 0x020F5050, "ComboIn")

local last_oam, last_low = nil, nil
event.onframeend(function()
  if emu.framecount() < FIRST - 2 then return end
  local oam = hex_bytes(OAM_HUD, OAM_LEN)
  if oam ~= last_oam then
    out:write("O;", emu.framecount(), ";", oam, "\n")
    last_oam = oam
  end
  local low = hex_bytes(OAM_LOW, OAM_LOW_LEN)
  if low ~= last_low then
    out:write("B;", emu.framecount(), ";", low, "\n")
    last_low = low
  end
end, "HudOam")

-- client.exit() de film_play.lua (fin de FILM_CHECK) : fermer le journal d'abord.
-- (Enveloppé sous pcall, comme probe2d.lua : sinon, le journal se ferme à la sortie du script.)
local exit = client.exit
pcall(function()
  client.exit = function()
    out:close()
    exit()
  end
end)

FILM_TRACE = "C:/hadron/traces/react_film.log"
FILM_PLACE = true
FILM_MUTE = true
FILM_QUIET_BEFORE = true
FILM_CHECK = "C:/hadron/traces/hud_probe_check.log"
dofile("C:/hadron/tools/bizhawk-lua/film_play.lua")
