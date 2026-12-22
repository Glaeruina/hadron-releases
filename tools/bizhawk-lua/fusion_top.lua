-- Phase 9, sous-étape 5 (EXP-051, relevé 2) : l'écran du haut pendant la scène de la Fusion pure.
-- ROM USA. Lancé par l'assistant. Aucun appel externe : tout est lu par le bus de l'ARM9.
--
-- Image : la scène `fusion` de pickup_film.lua (celle de fusion_draw.lua, rejouée sous le nom
-- `gun_gun001`), et, à chaque image de 4440 à 4600, ce que l'écran du haut a sous la main :
-- ses réglages, la copie que le jeu y recopie au VBlank (Pending2DRegsA), les fiches des
-- étiquettes du HUD et l'OAM du haut, plus la capture.
--
-- Le HUD (H) se prend en r0 à l'entrée de HudDrawLabels (0x020FFE0C), une fois par tour.
--
-- Sortie (dossier traces/probe/fusion_top/, à créer avant) :
--   gun_gun001.log                  le film (identique à celui de fusion_draw.lua)
--   gun_gun001_<N>.png              capture des deux écrans à la fin de l'image N
--   top.log, champs séparés par « ; » :
--     H;image;H                      entrée de HudDrawLabels (l'objet HUD), hex
--     L;image;H + 0x3C..0x7B         les deux fiches d'étiquettes (0x20 octets chacune), hex,
--                                    à l'entrée de HudDrawLabels
--     T;image;DISPCNT A;WININ;WINOUT;BLDCNT;BLDALPHA;MASTER_BRIGHT A;MASTER_BRIGHT B;
--       Pending2DRegsA (0x40 octets);Pending2DRegsB (0x40 octets)   fin d'image, hex
--     O;image;OAM A, cases 0 à 127 (0x400 octets)                    fin d'image, quand elle change
--     E;image;erreur                 erreur Lua dans un guet
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/fusion_top.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local DIR = "C:/hadron/traces/probe/fusion_top/"
local FROM, TO = 4440, 4600
local top = assert(io.open(DIR .. "top.log", "w"))
local last_oam = nil

local function hex_bytes(addr, len)
  local bytes = memory.read_bytes_as_array(addr, len, BUS)
  local t = {}
  for i = 1, #bytes do t[i] = string.format("%02X", bytes[i]) end
  return table.concat(t)
end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function u16(a) return memory.read_u16_le(a, BUS) end
local function watching()
  local n = emu.framecount()
  return FILM_SCENE ~= nil and n >= FROM and n <= TO
end

event.on_bus_exec(function()
  if not watching() then return end
  local ok, err = pcall(function()
    local h = emu.getregister("ARM9 r0")
    local n = emu.framecount()
    top:write("H;", n, ";", string.format("%08X", h), "\n")
    top:write("L;", n, ";", hex_bytes(h + 0x3C, 0x40), "\n")
  end)
  if not ok then top:write("E;", emu.framecount(), ";", tostring(err), "\n") end
end, 0x020FFE0C, "FusionTopLabels")

event.onframeend(function()
  if not watching() then return end
  local ok, err = pcall(function()
    local n = emu.framecount()
    top:write("T;", n, ";", string.format("%08X;%04X;%04X;%04X;%04X;%04X;%04X",
      u32(0x04000000), u16(0x04000048), u16(0x0400004A), u16(0x04000050), u16(0x04000052),
      u16(0x0400006C), u16(0x0400106C)), ";", hex_bytes(0x020C8410, 0x40), ";",
      hex_bytes(0x020C82A8, 0x40), "\n")
    local oam = hex_bytes(0x07000000, 0x400)
    if oam ~= last_oam then
      top:write("O;", n, ";", oam, "\n")
      last_oam = oam
    end
  end)
  if not ok then top:write("E;", emu.framecount(), ";", tostring(err), "\n") end
end, "FusionTopFrame")

PICKUP_SCENES = function(t)
  for _, s in ipairs(t.scenes) do
    if s.name == "fusion" then
      local copy = {}
      for k, v in pairs(s) do copy[k] = v end
      copy.name = "gun_gun001"
      copy.out = "probe/fusion_top/gun_gun001.log"
      return { copy }
    end
  end
  error("scène fusion introuvable")
end
PICKUP_DONE = function() top:close() end
SWEEP_OUT = "probe/fusion_top/"
SHOTS = true
SHOTS_AT = {}
for n = FROM, TO do SHOTS_AT[#SHOTS_AT + 1] = n end
dofile("C:/hadron/tools/bizhawk-lua/pickup_film.lua")
