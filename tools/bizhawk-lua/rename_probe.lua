-- Phase 12, étape 12.4, jour 1, partie c1 (EXP-073) : l'écran de saisie du nom d'une partie
-- neuve (RenameScreenRun, mode 1), tour par tour. ROM USA. Lancé par l'assistant, depuis l'allumage,
-- avec le film du jour 1 (screens.lua) et une configuration à part (mkconfig.py … empty).
--
-- Image : deux guets seulement. À l'ouverture (RenameScreenInit) on note l'image ; à l'entrée de
-- chaque pas (RenameScreenStep), l'état de l'écran tel que l'a laissé le pas d'avant, et la
-- luminosité. Puis, pour le départ du jour 1, l'entrée d'AdvDirectorInit et de AdvDirectorRun.
--
-- Sortie : <HADRON_OUT>rename_probe.log :
--   I;image;mode;max                      RenameScreenInit (0x020F36C0 ; r0 = la fiche, r1 = l'écran)
--   R;image;verrous (+0xC);saisie (+8);zone (+0x10);onglet (+0x60);colonne (+0x64);ligne (+0x68);
--     oui (+0x6C);longueur (+0x5C);nom (+0x1C, hexa);MASTER_BRIGHT A;B;FramesSinceLastTick
--     (0x020C85AC : les images écoulées depuis le tour d'avant)          entrée de RenameScreenStep
--                                                                          (0x020F356C ; r1 = l'écran)
--   D;image;générateur                    entrée d'AdvDirectorInit (0x0213AC40 ; g_rand 0x020C85B0)
--   T;image;état;carte;x;y;v6,v7,v8,v9,v0xC,v0xD,v0x84;générateur
--                                         entrée d'AdvDirectorRun (0x02137604), les 40 premiers
-- Lancement : HADRON_OUT=… HADRON_KEYS=…/day1.keys HADRON_FRAMES=2110 … --lua=…/rename_probe.lua

local BUS = "ARM9 System Bus"
local OUT = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local log = assert(io.open(OUT .. "rename_probe.log", "w"))
local base = emu.framecount()
local function film() return emu.framecount() - base end
local function u8(a) return memory.read_u8(a, BUS) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function w(...) log:write(table.concat({ ... }, ";"), "\n"); log:flush() end

-- L'overlay 0 : l'instruction d'entrée lue au premier passage n'est pas connue d'avance ; on
-- vérifie seulement que l'écran pointé est dans la mémoire principale.
event.on_bus_exec(function()
  local p, s = reg(0), reg(1)
  w("I", film(), s32(p), string.format("%08X", s))
end, 0x020F36C0, "RenameProbeInit")

event.on_bus_exec(function()
  local s = reg(1)
  if s < 0x02000000 or s >= 0x02400000 then return end
  local name = {}
  for k = 0, 23 do
    local c = u8(s + 0x1C + k)
    if c == 0 then break end
    name[#name + 1] = string.format("%02X", c)
  end
  w("R", film(), s32(s + 0xC), s32(s + 8), s32(s + 0x10), s32(s + 0x60), s32(s + 0x64),
    s32(s + 0x68), s32(s + 0x6C), s32(s + 0x5C), table.concat(name),
    memory.read_u16_le(0x0400006C, BUS), memory.read_u16_le(0x0400106C, BUS), s32(0x020C85AC))
end, 0x020F356C, "RenameProbeStep")

-- Le générateur (g_rand, 0x020C85B0 : x) à l'entrée d'AdvDirectorInit ; les variables de partie
-- (bloc 0x020CB4E8 + 0x2F24 + 4 n) au premier tour.
local function vars()
  local t = {}
  for _, n in ipairs({ 6, 7, 8, 9, 0xC, 0xD, 0x84 }) do t[#t + 1] = s32(0x020CE40C + 4 * n) end
  return table.concat(t, ",")
end
event.on_bus_exec(function()
  if u32(0x0213AC40) ~= 0 then w("D", film(), string.format("%08X", u32(0x020C85B0))) end
end, 0x0213AC40, "RenameProbeDirInit")

local tours = 0
event.on_bus_exec(function()
  if u32(0x02137604) ~= 0xE92D4FF0 or tours >= 40 then return end
  local d = u32(0x02167190)
  if d < 0x02000000 or d >= 0x02400000 then return end
  local p = d + 0x4C88 + u8(d + 0x2D0) * 0x1F0
  tours = tours + 1
  w("T", film(), s32(d + 0x1CC), u32(u32(0x021671F4)), s32(p + 0x68) >> 12, s32(p + 0x6C) >> 12,
    vars(), string.format("%08X", u32(0x020C85B0)))
end, 0x02137604, "RenameProbeTour")

dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
