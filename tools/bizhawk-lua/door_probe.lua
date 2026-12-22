-- 12.4, jour 1, partie d3 (EXP-073) : les portes de la carte et le héros, à chaque fin d'image
-- d'une plage du film. ROM USA. Lancé par l'assistant (story_shots.sh, HADRON_SCRIPT=door_probe.lua).
--
-- Image : la porte d'une carte reste-t-elle ouverte, ou se referme-t-elle, pendant la marche
-- d'arrivée du héros ? On note, image par image, ce que le jeu range dans chaque porte et dans
-- le héros.
--
-- Variables : celles de screens.lua, plus HADRON_DOOR_FROM et HADRON_DOOR_TO (images du film).
-- Sortie : <HADRON_OUT>door_probe.log :
--   P;image;porte n;présente (+0);ouverte (+4);déclenchée (+8);forcée (+0xC);cellule (+0x10)
--     (les portes du directeur D = [0x02167190] + 0xE44, 0x3C octets ; seulement les présentes)
--   H;image;x;y (cases);orientation (+0x8C);boîte (+0xA0);+0x80;état du directeur (+0x1CC)
--     (le personnage joué : n° [D + 0x2D0] dans la table [0x02167180], 0x1F0 octets)

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local from = tonumber(os.getenv("HADRON_DOOR_FROM") or "0")
local to = tonumber(os.getenv("HADRON_DOOR_TO") or "0")
local base = tonumber(os.getenv("HADRON_BASE") or "") or emu.framecount()
local log = assert(io.open(DIR .. "door_probe.log", "w"))

local function u8(a) return memory.read_u8(a, BUS) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end

event.onframeend(function()
  local image = emu.framecount() - base
  if image < from or image > to then return end
  local d = u32(0x02167190)
  if d < 0x02000000 or d >= 0x02400000 then return end
  for n = 0, 9 do
    local p = d + 0xE44 + 0x3C * n
    if s32(p) ~= 0 then
      log:write(table.concat({ "P", image, n, s32(p), s32(p + 4), s32(p + 8), s32(p + 0xC),
        s32(p + 0x10) }, ";"), "\n")
    end
  end
  local actors = u32(0x02167180)
  if actors >= 0x02000000 and actors < 0x02400000 then
    local a = actors + 0x1F0 * u8(d + 0x2D0)
    log:write(table.concat({ "H", image, s32(a + 0x68) >> 15, s32(a + 0x6C) >> 15, s32(a + 0x8C),
      s32(a + 0xA0), u8(a + 0x80), s32(d + 0x1CC) }, ";"), "\n")
  end
  log:flush()
end, "DoorProbe")

dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
