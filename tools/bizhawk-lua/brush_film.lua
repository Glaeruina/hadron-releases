-- Phase 12, étape 12.5, partie B (le concours de nettoyage, BrushBattle) : le carnet de la scène de
-- nettoyage seule (BrushContestRun, état de jeu 0x2E). ROM USA. Chargé par shop_releve.lua quand
-- HADRON_BRUSH=1 (relevé des films du développeur, traces/brush/*.bk2).
--
-- Image : le carnet de G5 (garage_film.lua, lignes U et J) lisait l'établi à sa place fixe dans le
-- Garage (G + 0xF794) ; ici l'écran du nettoyage vit dans un bloc alloué par BrushContestRun
-- (bloc + 0xC), que BrushSceneUpdate reçoit en r0 à chaque image.
--
-- Sortie : <HADRON_OUT>brush_film.log (HADRON_OUT : le dossier de shop_releve.lua) :
--   Q;image;générateur (g_rand 0x020C85B0, hexa);dernier tiré (0x020CEDD4);5 noms de pièces
--       BrushContestRun (0x020548AC, r0 = la demande : 5 pointeurs de noms)
--   K;image;FramesSinceLastTick (0x020C85AC);générateur (hexa)        BrushSceneUpdate (0x02054670)
--   U;actif (+0x54);mode (+0x64);tache (+0xC4);drapeaux (+0xBC, hexa);chiffon (+0xC0);usure du
--     Super (+0x27C);chiffons Normal, Super, Dirty (+0xE4, +0xE8, +0xEC);gestionnaire (+0x60);
--     occupation (+0x5C);les 12 compteurs de saleté des taches (segments + 0x20 + 0x40 n)
--   T;horloge de départ (+0x70, bas;haut);horloge du tout propre (+0x78, bas;haut) (hexa)
--   P;les deux relevés du stylet (TouchState, 0x020C85CC : 8 mots de 16 bits)
--   G;16 mots de g_pad (0x020C85F4, hexa)
--   J;tache;ses 8 voisines (une fois par ouverture, comme garage_film.lua)
--   R;image;tout propre;Super;Normal;Dirty;usure;durée en s   le résultat (demande + 0x2C, 6 mots),
--       lu à l'entrée de BrushScreenClose (0x02009F64, r0 = bloc + 0xC ; [bloc] = la demande)

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local log = assert(io.open(DIR .. "brush_film.log", "w"), "dossier de sortie absent : " .. DIR)
local base = emu.framecount()

local function s32(a) return memory.read_s32_le(a, BUS) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function text(a)
  local s = {}
  for k = 0, 15 do
    local c = memory.read_u8(a + k, BUS)
    if c == 0 then break end
    s[#s + 1] = string.char(c)
  end
  return table.concat(s)
end

local seen = false
-- L'écran du nettoyage du dernier tour (bloc + 0xC), pour les relevés de la puce.
local screen = nil

event.on_bus_exec(function()
  local q = emu.getregister("ARM9 r0")
  local l = { "Q", emu.framecount() - base, string.format("%08X", u32(0x020C85B0)),
    memory.read_u8(0x020CEDD4, BUS) }
  for k = 0, 4 do l[#l + 1] = text(u32(q + 4 * k)) end
  log:write(table.concat(l, ";"), "\n")
  seen = false
end, 0x020548AC, "BrushFilmContest")

event.on_bus_exec(function()
  local block = emu.getregister("ARM9 r0")
  screen = block + 0xC
  local b = block + 0xC
  log:write("K;", emu.framecount() - base, ";", s32(0x020C85AC), ";",
    string.format("%08X", u32(0x020C85B0)), "\n")
  local u = { "U", s32(b + 0x54), s32(b + 0x64), s32(b + 0xC4), string.format("%X", u32(b + 0xBC)),
    s32(b + 0xC0), s32(b + 0x27C), s32(b + 0xE4), s32(b + 0xE8), s32(b + 0xEC), s32(b + 0x60),
    s32(b + 0x5C) }
  local links = u32(b + 0x32D4)
  local seg = links ~= 0 and u32(links + 0x10) or 0
  for n = 0, 11 do u[#u + 1] = seg ~= 0 and s32(seg + 0x20 + 0x40 * n) or "" end
  log:write(table.concat(u, ";"), "\n")
  log:write(string.format("T;%X;%X;%X;%X\n", u32(b + 0x70), u32(b + 0x74), u32(b + 0x78),
    u32(b + 0x7C)))
  local p = { "P" }
  for k = 0, 7 do p[#p + 1] = memory.read_u16_le(0x020C85CC + 2 * k, BUS) end
  log:write(table.concat(p, ";"), "\n")
  local g = { "G" }
  for k = 0, 15 do g[#g + 1] = string.format("%04X", memory.read_u16_le(0x020C85F4 + 2 * k, BUS)) end
  log:write(table.concat(g, ";"), "\n")
  if not seen and seg ~= 0 then
    seen = true
    for n = 0, 11 do
      local j = { "J", n }
      for k = 0, 7 do j[#j + 1] = s32(seg + 0x40 * n + 0x3C + 4 * k) end
      log:write(table.concat(j, ";"), "\n")
    end
  end
end, 0x02054670, "BrushFilmTour")

-- Les chiffons de la partie (bloc de partie 0x020CB4E8) : avec HADRON_CLOTHS=1, le don de G5
-- (garage_film.lua) : un Super (ITM05) usé à 340 sur 350 et deux Dirty (ITM06), dans la mémoire de
-- l'émulateur seulement, pour voir si le concours les offre et ce que BrushResultApplyCloths en fait.
--   M;image;os;12 mots   la matrice de dessin de chaque os du Robo, aux images de HADRON_GPU
--   I;image;drapeaux ITM04 à 06 (bloc + 0xA5 + rang, hexa);compteurs (+ 0x1E);usure (+ 0x2E84)
--     à chaque changement (la première ligne : l'état de départ, après le don)
local GAME = 0x020CB4E8
if os.getenv("HADRON_CLOTHS") == "1" then
  for item, count in pairs({ [5] = 1, [6] = 2 }) do
    memory.write_u8(GAME + 0xA5 + item, 0x0F, BUS)
    memory.write_u8(GAME + 0xA5 + 0x1E + item, count, BUS)
  end
  memory.write_s32_le(GAME + 0x2E84, 340, BUS)
  log:write("#;chiffons Super ×1 (usé à 340) et Dirty ×2 donnés\n")
end
-- B4 : avec HADRON_GPU (images, virgules, depuis le début du film), un relevé de la puce 3D à
-- chacune (gpu3d.lua, mode « full ») → <HADRON_OUT>brush_gpu.log et <HADRON_OUT>vram/ (créé
-- par shop_releve.sh), pour comparer nos polygones à ceux du jeu.
local gpu_at = {}
for n in (os.getenv("HADRON_GPU") or ""):gmatch("%d+") do gpu_at[tonumber(n)] = true end
if next(gpu_at) then
  GPU3D_SERVER = DIR .. "gpu3d"
  GPU3D_MATCH = "shop_releve.lua"
  dofile("C:/hadron/tools/bizhawk-lua/gpu3d.lua")
end
local cloths = ""
event.onframeend(function()
  local at = emu.framecount() - base
  if gpu_at[at] then
    gpu_at[at] = nil
    -- M;image;os;matrice 4×3 de dessin du Robo (HiRobo, liens + 4 ; + 0x6C + 0x1F0 os + 0xB8)
    if screen then
      local robo = u32(u32(screen + 0x32D4) + 4)
      for j = 0, 19 do
        local row = { "M", at, j }
        for k = 0, 11 do row[#row + 1] = s32(robo + 0x6C + 0x1F0 * j + 0xB8 + 4 * k) end
        log:write(table.concat(row, ";"), "\n")
      end
    end
    log:flush()
    if not gpu3d_read("full", DIR .. "brush_gpu.log", at, DIR .. "brush_gpu.err", DIR .. "vram") then
      log:write("#;erreur Python;", at, "\n")
    end
    if not next(gpu_at) then gpu3d_stop() end
  end
  local l = {}
  for item = 4, 6 do l[#l + 1] = string.format("%02X", memory.read_u8(GAME + 0xA5 + item, BUS)) end
  for item = 4, 6 do l[#l + 1] = memory.read_u8(GAME + 0xA5 + 0x1E + item, BUS) end
  l[#l + 1] = s32(GAME + 0x2E84)
  local now = table.concat(l, ";")
  if now ~= cloths then
    cloths = now
    log:write("I;", emu.framecount() - base, ";", now, "\n")
  end
end, "BrushFilmCloths")

event.on_bus_exec(function()
  local b = emu.getregister("ARM9 r0")
  local r = u32(b - 0xC) + 0x2C
  local l = { "R", emu.framecount() - base }
  for k = 0, 5 do l[#l + 1] = s32(r + 4 * k) end
  log:write(table.concat(l, ";"), "\n")
  log:flush()
end, 0x02009F64, "BrushFilmClose")
