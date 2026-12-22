-- Phase 8, sous-étape 1, pas 4 : EXP-025, relevé 9. La pose de LT_01 pendant le retour de
-- sa transformation (état 36, images 4598 à 4614 du film), os par os. Sans personne devant.
-- ROM USA. Lancé par l'assistant.
--
-- Rejoue le film d'anim_film.lua avec LT_01 (equip_body), et, pendant la fenêtre, reprend
-- les guets de pose_probe.lua (EXP-019, relevé 10) :
--   - 0x020F4CC0 (calcul de la pose, r0 = S) ;
--   - 0x020A5E1C (dessin de l'objet du corps, r0 = S + 0x268) : la chaîne des objets
--     d'animation (image, poids, ressource, fonction, suivant ; 8 mots de la ressource) ;
--   - 0x020FA320 (rappel du second passage) : n° de l'os et son résultat d'animation (22 mots) ;
--   - 0x020E979C : la matrice relue de la case 0x19 (le canon).
--
-- Sortie : traces/lt01_pose.log (format de pose_probe.log : P, R, A, J, M) ; le film dans
-- traces/lt01_film.log.

local BUS = "ARM9 System Bus"
local S = 0x021C0248
local ROB = S + 0x268
local FIRST, LAST = 4598, 4614

local probe = assert(io.open("C:/hadron/traces/lt01_pose.log", "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function u32(addr) return memory.read_u32_le(addr, BUS) end
local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function words(addr, n)
  local out = {}
  for k = 0, n - 1 do out[#out + 1] = s32(u32(addr + 4 * k)) end
  return table.concat(out, ";")
end
local function window()
  local f = emu.framecount()
  return f >= FIRST and f <= LAST
end

local inside, pass = false, 0
event.on_bus_exec(function()
  if not window() then inside = false return end
  inside = reg(0) == S
  if not inside then return end
  pass = 0
  probe:write("P;", emu.framecount(), ";", words(reg(1), 3), "\n")
end, 0x020F4CC0, "PoseIn")

event.on_bus_exec(function()
  if not inside or reg(0) ~= ROB then return end
  pass = pass + 1
  local obj, n = u32(ROB + 0x10), 0
  while obj ~= 0 and n < 4 do
    probe:write("A;", emu.framecount(), ";", pass, ";", n, ";", string.format("%08X", obj), ";",
      words(obj, 5), ";", words(u32(obj + 8), 8), "\n")
    obj, n = u32(obj + 0x10), n + 1
  end
end, 0x020A5E1C, "Draw")

event.on_bus_exec(function()
  if not inside then return end
  local rs = reg(0)
  if u32(u32(rs + 4) + 0x2C) ~= S then return end
  probe:write("J;", emu.framecount(), ";2;", memory.read_u8(rs + 0xAE, BUS), ";",
    string.format("%X", u32(rs + 8)), ";", words(u32(rs + 0xB4), 22), "\n")
end, 0x020FA320, "Joint2")

event.on_bus_exec(function()
  if not inside then return end
  probe:write("M;", emu.framecount(), ";canon;", words(reg(0), 12), "\n")
  probe:flush()
end, 0x020E979C, "MatGun")

BODY_OVERRIDE = "LT_01"
OUT_OVERRIDE = "C:/hadron/traces/lt01_film.log"
dofile("C:/hadron/tools/bizhawk-lua/anim_film.lua")
