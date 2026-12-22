-- Phase 9, sous-étapes 3 + 4 (EXP-045, relevé 1) : l'écran du bas pendant la Fusion pure, en vrai
-- combat. ROM USA. Lancé par l'assistant. Aucun appel externe : tout est lu par le bus de l'ARM9.
--
-- Image : le vrai combat de stage001 n'autorise pas la Fusion pure (EXP-044) ; on l'y force
-- (H + 0xA8 = 1 : le combat la montre ; G + 0x20 = 1 : autorisée ; G = S + 0x2C8, EXP-032), la
-- jauge au tiers, puis pleine, puis le stylet ; et on filme l'écran du bas à chaque image.
--
-- Le HUD (H) se prend en r0 à l'entrée de HudDrawLower : [0x021C9A3C + 0x9838] vaut 0 dans cette
-- sauvegarde (premier essai : l'écriture était partie en 0xA8). Les écritures se font au premier
-- passage dans HudDrawLower.
--
-- Déroulé (images depuis le chargement de vrai-combat-deploye.State, IA de l'adversaire muette) :
--   premier dessin du bas : H + 0xA8 = 1, G + 0x20 = 1, jauge G + 0x0C = 150 ;
--   150  : jauge = maximum (G + 0x14) : « Tap for Soulboost » ;
--   350  : stylet posé 4 images au milieu de l'écran du bas : la fusion ;
--   2 400: fin.
--
-- Sortie : traces/fusion_lower/fusion_lower.log (le dossier doit exister)
--   D;image;H;H+0xA0..0xFF;H+0x318..0x32F;nombre de lecteurs du bas;lecteurs (0x54 octets
--     chacun, séparés par des virgules);G (S + 0x2C8, 0x3C octets)
--                                         entrée de HudDrawLower (0x020FF364), hex
--   E;image;erreur                        erreur Lua dans le guet (il ne s'arrête pas)
--   B;image;octets                        OAM du bas, cases 0 à 127 (0x07000400), quand elle change
--   P;image;octets                        palettes du bas (0x05000400, fonds puis sprites, 1 Kio),
--                                         quand elles changent
--   R;image;DISPCNT B;BG0CNT B;BLDCNT B;BLDALPHA B;MASTER_BRIGHT B   fin d'image, s'ils changent
--   K;image;quoi                          ce que fait le script
--   S;image;fichier                       capture des deux écrans, à chaque image
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/fusion_lower.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local DIR = "C:/hadron/traces/fusion_lower/"
local STATE = "C:/Emulators/BizHawk/NDS/State/vrai-combat-deploye.State"
local S = 0x021C0614
local S2 = 0x021C40E0
local G = S + 0x2C8
local FRAMES = 2400
local out = assert(io.open(DIR .. "fusion_lower.log", "w"))
-- Les trois réglages de la Fusion pure que HudInit reçoit de la préparation du combat (code lu,
-- 0x02101354) : H + 0xA8 (la jauge montrée), H + 0xB0 (jauge active : cellules 22 à 24, et à
-- jauge pleine la pulsation et la cellule 23), H + 0xB4 (« Tap for Soulboost »). Relevé 1 :
-- A8 seul (traces/fusion_lower/fusion_lower_a8.log) ; relevé 2 (défaut) : les trois.
local FLAGS = FUSION_FLAGS or { [0xA8] = 1, [0xB0] = 1, [0xB4] = 1 }
local running = false
local forced = false
local last_oam, last_pal, last_regs = nil, nil, nil

local function hex_bytes(addr, len)
  local bytes = memory.read_bytes_as_array(addr, len, BUS)
  local t = {}
  for i = 1, #bytes do t[i] = string.format("%02X", bytes[i]) end
  return table.concat(t)
end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function reg(n) return emu.getregister("ARM9 r" .. n) end

local function on_lower()
  local h = reg(0)
  if not forced then
    forced = true
    for off, v in pairs(FLAGS) do memory.write_u32_le(h + off, v, BUS) end
    memory.write_s32_le(G + 0x20, 1, BUS)
    memory.write_s32_le(G + 0x0C, 150, BUS)
    out:write("K;", emu.framecount(), ";H=", string.format("%08X", h), " ; H+0xA8 = ",
      FLAGS[0xA8] or 0, ", H+0xB0 = ", FLAGS[0xB0] or 0, ", H+0xB4 = ", FLAGS[0xB4] or 0,
      ", autorisée, jauge 150\n")
  end
  local objects = u32(h + 0x5F4)
  local count = memory.read_u16_le(u32(h + 0x5E4), BUS)
  local anims = {}
  for i = 0, count - 1 do anims[#anims + 1] = hex_bytes(objects + 0x54 * i, 0x54) end
  out:write("D;", emu.framecount(), ";", string.format("%08X", h), ";", hex_bytes(h + 0xA0, 0x60),
    ";", hex_bytes(h + 0x318, 0x18), ";", count, ";", table.concat(anims, ","), ";",
    hex_bytes(G, 0x3C), "\n")
end

event.on_bus_exec(function()
  if not running then return end
  local ok, err = pcall(on_lower)
  if not ok then out:write("E;", emu.framecount(), ";", tostring(err), "\n") end
end, 0x020FF364, "FusionLower")

-- L'IA de l'adversaire muette (comme end_film.lua).
event.on_bus_exec(function()
  if not running or reg(0) ~= S2 then return end
  memory.write_u16_le(S2 + 0x3ABC, 0, BUS)
  memory.write_u16_le(S2 + 0x3ABE, 0, BUS)
  memory.write_u16_le(S2 + 0x3AC0, 0, BUS)
end, 0x020F5050, "FusionMute")

event.onframeend(function()
  if not running then return end
  local n = emu.framecount()
  local oam = hex_bytes(0x07000400, 0x400)
  if oam ~= last_oam then
    out:write("B;", n, ";", oam, "\n")
    last_oam = oam
  end
  local pal = hex_bytes(0x05000400, 0x400)
  if pal ~= last_pal then
    out:write("P;", n, ";", pal, "\n")
    last_pal = pal
  end
  local regs = string.format("%08X;%04X;%04X;%04X;%04X", u32(0x04001000),
    memory.read_u16_le(0x04001008, BUS), memory.read_u16_le(0x04001050, BUS),
    memory.read_u16_le(0x04001052, BUS), memory.read_u16_le(0x0400106C, BUS))
  if regs ~= last_regs then
    out:write("R;", n, ";", regs, "\n")
    last_regs = regs
  end
  local file = DIR .. "fusion_" .. n .. ".png"
  client.screenshot(file)
  out:write("S;", n, ";", file, "\n")
end, "FusionFrame")

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
running = true
for k = 0, FRAMES - 1 do
  if k == 150 then
    memory.write_s32_le(G + 0x0C, memory.read_s32_le(G + 0x14, BUS), BUS)
    out:write("K;", emu.framecount(), ";jauge pleine\n")
  end
  local touch = k >= 350 and k < 354
  if k == 350 then out:write("K;", emu.framecount(), ";stylet\n") end
  joypad.set(touch and { Touch = true } or {})
  if touch then joypad.setanalog({ ["Touch X"] = 128, ["Touch Y"] = 96 }) end
  emu.frameadvance()
end
running = false
out:close()
client.exit()
