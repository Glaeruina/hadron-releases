-- 12.4, jour 1, partie d3 (EXP-073) : la machine à écrire des répliques (TextPrintf), à chaque fin
-- d'image d'une plage du film. ROM USA. Lancé par l'assistant (story_shots.sh, STORY_SCRIPT=type_probe.lua).
--
-- Image : quand la première lettre d'une réplique paraît-elle ? On note, image par image, le
-- compteur entre deux lettres, le délai, la lecture et le mode « tout d'un coup » du contexte
-- de texte, avec l'état du directeur.
--
-- Variables : celles de screens.lua, plus HADRON_TYPE_FROM et HADRON_TYPE_TO (images du film).
-- Sortie : <HADRON_OUT>type_probe.log :
--   T;image;compteur (+0x14);lecture (+0x18);tout d'un coup (+0x1C);délai (+0x2D);délai de base
--     (+0x2E);état du directeur (+0x1CC);trajet n° 0 (D + 0x9E0) : actif;étape;compteur;x;y;
--     compteur de l'annonce du combat (D + 0x14370)
--     (le contexte = [0x020D834C] ; le directeur D = [0x02167190])

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local from = tonumber(os.getenv("HADRON_TYPE_FROM") or "0")
local to = tonumber(os.getenv("HADRON_TYPE_TO") or "0")
local base = tonumber(os.getenv("HADRON_BASE") or "") or emu.framecount()
local log = assert(io.open(DIR .. "type_probe.log", "w"))

local function u8(a) return memory.read_u8(a, BUS) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function ok(p) return p >= 0x02000000 and p < 0x02400000 end

event.onframeend(function()
  local image = emu.framecount() - base
  if image < from or image > to then return end
  local c = u32(0x020D834C)
  local d = u32(0x02167190)
  if not ok(c) then return end
  log:write(table.concat({ "T", image, s32(c + 0x14), s32(c + 0x18), s32(c + 0x1C), u8(c + 0x2D),
    u8(c + 0x2E), ok(d) and s32(d + 0x1CC) or -1,
    -- Le trajet de défilement n° 0 du directeur (D + 0x9E0, la secousse `08 L`) : actif,
    -- étape, compteur, position x et y (20.12).
    ok(d) and s32(d + 0x9E4) or -1, ok(d) and u8(d + 0x9F0) or -1, ok(d) and s32(d + 0x9F4) or -1,
    ok(d) and s32(d + 0x9F8) or -1, ok(d) and s32(d + 0x9FC) or -1,
    -- Le compteur de l'annonce du combat (D + 0x14370, état 0x23).
    ok(d) and s32(d + 0x14370) or -1 }, ";"), "\n")
  log:flush()
end, "TypeProbe")

dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
