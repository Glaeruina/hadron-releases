-- Phase 12, étape 12.4, la boutique, partie d4 : le personnage retenu par le script à travers la
-- boutique. ROM USA. Lancé par l'assistant, BizHawk rejouant un film du développeur (--movie).
--
-- Image : on regarde trois cases de la mémoire à chaque image et on note chaque fois qu'elles
-- changent : la copie rangée au départ de la carte (AdvDirectorStateStore) et l'original dans le
-- directeur.
--
-- Variables : HADRON_OUT (fichier de sortie), HADRON_FRAMES (dernière image).
-- Sortie : #;film ; puis W;image;rangé 0x020D08E4 (personnage);0x020D08E8 (orientation);
--   0x020D08EC (mode);directeur (0 sans carte);+0x1130;+0x1134;+0x1138;état 0x020CEC0C

local BUS = "ARM9 System Bus"
local OUT = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local LAST = tonumber(os.getenv("HADRON_FRAMES") or "5200")

local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function u32(a) return memory.read_u32_le(a, BUS) end

local log = assert(io.open(OUT, "w"))
log:write("#;film;", movie.filename(), "\n")
-- Qui écrit le personnage retenu (directeur en 0x021EFC00 dans ces films : +0x1130) après
-- HADRON_FROM : X;image;r15;r14;valeur écrite (r0 à r3).
local FROM = tonumber(os.getenv("HADRON_FROM") or "0")
event.onmemorywrite(function()
  if emu.framecount() >= FROM then
    local r = function(n) return string.format("%08X", emu.getregister("ARM9 r" .. n)) end
    log:write("X;", emu.framecount(), ";", r(15), ";", r(14), ";", r(0), ";", r(1), ";", r(2),
      ";", r(3), "\n")
  end
end, 0x021F0D30, "held", BUS)
local before = ""
while emu.framecount() <= LAST do
  local d = u32(0x02167190)
  local held = { 0, 0, 0 }
  if d >= 0x02000000 and d < 0x02400000 then
    held = { s32(u32(d + 0x1130)), s32(u32(d + 0x1134)), s32(u32(d + 0x1138)) }
  else
    d = 0
  end
  local line = table.concat({
    s32(u32(0x020D08E4)), s32(u32(0x020D08E8)), s32(u32(0x020D08EC)),
    string.format("%08X", d), held[1], held[2], held[3], u32(0x020CEC0C),
  }, ";")
  if line ~= before then
    log:write("W;", emu.framecount(), ";", line, "\n")
    log:flush()
    before = line
  end
  emu.frameadvance()
end
log:close()
client.exit()
