-- Phase 12, étape 12.4 (EXP-073) : sonde de la frappe d'une réplique. ROM USA. Lancé par l'assistant
-- après la téléportation (teleport.lua, HADRON_NEXT), avec les touches du pilote (screens.lua).
--
-- Image : on regarde par-dessus l'épaule de la machine à écrire. À chaque appel de TextPrintf
-- (0x02063018), on note où elle en est : la place de lecture dans le message, le compteur du
-- délai entre deux lettres, la vitesse, les drapeaux ; et le début du message qu'on lui donne.
--
-- Question posée : pourquoi, sur les répliques du perroquet (balise de son 08 E) et sur une
-- réplique à balise 08 K, la frappe du jeu reste-t-elle sur la première lettre ?
--
-- Variables : celles de screens.lua (HADRON_OUT, HADRON_KEYS, HADRON_FRAMES ; HADRON_EVERY à 0),
--   HADRON_WINDOWS  les plages d'images à noter, « a-b,c-d » (images comptées depuis la main
--                   passée à ce script, comme le carnet de la carte).
-- Sortie : <HADRON_OUT>text_probe.log :
--   P;image;appelant;format;place;compteur;vitesse;référence;sauter;+0x20;+0x24;état;touches;appuis;début
--     place     +0x18 : la place de lecture dans le message développé
--     compteur  +0x14 : monte à chaque appel sans lettre, remis à 0 par une lettre
--     vitesse   +0x2D (signée), référence +0x2E
--     sauter    +0x1C : le reste du message d'un coup (A ou B)
--     début     les 24 premiers octets du message donné (hexadécimal)

local BUS = "ARM9 System Bus"
local OUT = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local base = emu.framecount()
local windows = {}
for a, b in (os.getenv("HADRON_WINDOWS") or ""):gmatch("(%d+)-(%d+)") do
  windows[#windows + 1] = { tonumber(a), tonumber(b) }
end
local function wanted(image)
  for _, w in ipairs(windows) do
    if image >= w[1] and image <= w[2] then return true end
  end
  return #windows == 0
end

local log = assert(io.open(OUT .. "text_probe.log", "w"), "dossier de sortie absent : " .. OUT)
log:write("#;départ;", base, "\n")
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function u8(a) return memory.read_u8(a, BUS) end
local function reg(n) return emu.getregister("ARM9 r" .. n) end

event.on_bus_exec(function()
  local image = emu.framecount() - base
  if not wanted(image) then return end
  local ctx = u32(0x020D834C)
  if ctx < 0x02000000 or ctx >= 0x02400000 then return end
  local d = u32(0x02167190)
  local state = (d >= 0x02000000 and d < 0x02400000) and s32(d + 0x1CC) or -1
  local format = reg(0)
  local head = {}
  if format >= 0x02000000 and format < 0x02400000 then
    for k = 0, 23 do head[#head + 1] = string.format("%02X", u8(format + k)) end
  end
  log:write(table.concat({ "P", image, string.format("%08X", reg(14)), string.format("%08X", format),
    s32(ctx + 0x18), s32(ctx + 0x14), memory.read_s8(ctx + 0x2D, BUS), memory.read_s8(ctx + 0x2E, BUS),
    s32(ctx + 0x1C), s32(ctx + 0x20), s32(ctx + 0x24), state,
    string.format("%04X", memory.read_u16_le(0x020C85FA, BUS)),
    string.format("%04X", memory.read_u16_le(0x020C85F6, BUS)), table.concat(head) }, ";"), "\n")
  log:flush()
end, 0x02063018, "TextProbe")

dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
