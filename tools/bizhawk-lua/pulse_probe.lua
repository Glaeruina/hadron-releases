-- M6-c0, étape 3 (2026-12-12) : l'horloge de la pulsation de la jauge de Fusion pure du panneau
-- de fin. ROM USA. Lancé par l'assistant (teleport_draw.sh, HADRON_DRAW_NEXT=pulse_probe.lua).
--
-- Image : on note, à chaque pas de la pulsation, l'horloge de la jauge avant le pas et le nombre
-- d'images que le tour compte ; et chaque allumage ou extinction de la pulsation.
--
-- Sortie : <HADRON_OUT>pulse.log
--   U;image;jauge;horloge avant (+0xB14);allumée (+0xB10);FramesSinceLastTick   entrée de SoulPanelGaugePulseTick
--   S;image;jauge;allumer (r0)                                                     entrée de SoulPanelGaugeSetPulse
-- Variables : HADRON_OUT ; HADRON_PULSE_FROM, HADRON_PULSE_TO (images du film, avec HADRON_FIRST) ;
-- puis npc_one_hp.lua (qui lit HADRON_SCRIPT).
local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local first = tonumber(os.getenv("HADRON_FIRST") or "1")
local base = emu.framecount() - first + 1 -- l'image du film = framecount - base
local from = tonumber(os.getenv("HADRON_PULSE_FROM") or "0")
local to = tonumber(os.getenv("HADRON_PULSE_TO") or "999999")
local log = assert(io.open(DIR .. "pulse.log", "w"))

local function film() return emu.framecount() - base + 1 end
local function on() local n = film() return n >= from and n <= to end

event.on_bus_exec(function()
  if not on() then return end
  local g = emu.getregister("ARM9 r0")
  log:write(string.format("U;%d;%08X;%d;%d;%d\n", film(), g, memory.read_s32_le(g + 0xB14, BUS),
    memory.read_s32_le(g + 0xB10, BUS), memory.read_s32_le(0x020C85AC, BUS)))
  log:flush()
end, 0x020642DC, "PulseProbeTick")

event.on_bus_exec(function()
  if not on() then return end
  log:write(string.format("S;%d;%08X;%d\n", film(), emu.getregister("ARM9 r1"), emu.getregister("ARM9 r0")))
  log:flush()
end, 0x020643EC, "PulseProbeSet")

dofile("C:/hadron/tools/bizhawk-lua/npc_one_hp.lua")
