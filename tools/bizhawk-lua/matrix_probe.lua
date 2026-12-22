-- Phase 9, EXP-038, palier 3 (ADR-0012) : les matrices que CRA envoie à la puce 3D. ROM USA.
-- Lancé par l'assistant. Lecture seule : aucun mot du jeu n'est écrit, aucun programme lancé.
--
-- Image : pour dessiner, la puce 3D a besoin de deux « lunettes » : la projection (comment la
-- scène se tasse vers l'écran : champ de vision, proche, lointain) et la caméra (d'où l'on
-- regarde, et vers où). Le jeu les fabrique dans la mémoire, les range dans le bloc global
-- de la NitroSystem, puis les envoie. On écoute les fonctions qui les fabriquent (entrées et
-- sorties) et on note ce que contient le bloc quand il part vers la puce.
--
-- Adresses lues dans le code (Ghidra sans interface, voir le rapport) :
--   0x02024304  CameraToGlb (notre nom) : r0 = fiche caméra ; projection depuis cam + 0..0x10,
--               caméra depuis l'œil cam + 0x14, le haut cam + 0x2C, la cible cam + 0x20
--   0x0206CBAC  G3i_PerspectiveW_ (nom NitroSDK supposé) : r0 sin, r1 cos, r2 aspect, r3 proche,
--               [sp] lointain, [sp + 4] échelle W, [sp + 8] envoi direct, [sp + 0xC] sortie
--   0x0206CD84  sa fin (r5 = sortie, matrice complète)
--   0x0206CA14  G3i_LookAt_ (nom NitroSDK supposé) : r0 œil, r1 haut, r2 cible (pointeurs),
--               r3 envoi direct, [sp] sortie (4 × 3)
--   0x0206CB98  sa fin quand la sortie n'est pas nulle (r7 = sortie)
--   0x020A359C  GlbFlushP : envoie le mot de mode + la projection (17 mots depuis 0x020DE260),
--               puis la caméra (12 mots depuis 0x020DE2A8) multipliée dans la projection
--   bloc global 0x020DE25C : + 4 mode, + 8 projection (16 mots), + 0x4C caméra (12 mots),
--               + 0xFC drapeaux ; 0x020DE49C / 4A8 / 4B4 : œil, haut, cible recopiés
--
-- Scène : le film des jambes Standard du balayage (pickup_film.lua, SWEEP_ONLY = leg;leg001),
-- écrit dans traces/probe/leg_leg001.log (doit rester identique à traces/shots/leg_leg001.log).
-- Le dossier traces/probe/ doit exister (Lua ne sait pas le créer).
--
-- Sortie : traces/probe/matrix_probe.log, champs séparés par « ; », N = emu.framecount()
-- (les guets notent toute la scène, chargement compris ; les images du film vont de
-- « #;début » à « #;fin » du film) :
--   #;matrix_probe;leg;leg001                          en tête
--   A;N;fiche;appelant;16 mots de la fiche (+0 à +0x3C) entrée de CameraToGlb
--   P;N;appelant;sin;cos;aspect;proche;lointain;échelle W;envoi direct;sortie
--                                                      entrée de G3i_PerspectiveW_
--   p;N;sortie;16 mots                                 sa matrice (si sortie ≠ 0)
--   L;N;appelant;œil (3);haut (3);cible (3);envoi direct;sortie
--                                                      entrée de G3i_LookAt_
--   l;N;sortie;12 mots                                 sa matrice (si sortie ≠ 0)
--   G;N;appelant;rang dans l'image;drapeaux +0xFC;mode +4;projection (16);caméra (12)
--                                                      GlbFlushP, seulement quand ce qu'il
--                                                      envoie change depuis la ligne G d'avant
--   B;N;appels de GlbFlushP dans l'image;projection (16);caméra (12);œil;haut;cible (bloc)
--                                                      le bloc à la fin de chaque image
-- Matrices : mots signés 20.12, rangés comme en mémoire (ligne par ligne, 4 × 4 ou 4 × 3).
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --fullscreen --lua=...\matrix_probe.lua ...\rom\cra-usa.nds

local BUS = "ARM9 System Bus"
local GLB = 0x020DE25C
local PROJ = GLB + 0x08
local CAMERA = GLB + 0x4C
local OUT = "C:/hadron/traces/probe/matrix_probe.log"

local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function u32(addr) return memory.read_u32_le(addr, BUS) end
local function i32(addr) return s32(u32(addr)) end
local function words(addr, n)
  local out = {}
  for k = 0, n - 1 do out[#out + 1] = i32(addr + 4 * k) end
  return table.concat(out, ";")
end

local f = assert(io.open(OUT, "w"))
local function write(...)
  f:write(table.concat({ ... }, ";"), "\n")
end
write("#", "matrix_probe", "leg", "leg001")

-- CameraToGlb : la fiche caméra reçue.
event.on_bus_exec(function()
  local cam = reg(0)
  write("A", emu.framecount(), hex(cam), hex(reg(14)), words(cam, 16))
end, 0x02024304, "CameraToGlb")

-- G3i_PerspectiveW_ : les huit arguments, puis la matrice rangée.
event.on_bus_exec(function()
  local sp = reg(13)
  write("P", emu.framecount(), hex(reg(14)), s32(reg(0)), s32(reg(1)), s32(reg(2)),
    s32(reg(3)), i32(sp), i32(sp + 4), i32(sp + 8), hex(u32(sp + 12)))
end, 0x0206CBAC, "PerspectiveW")
event.on_bus_exec(function()
  local out = reg(5)
  if out ~= 0 then write("p", emu.framecount(), hex(out), words(out, 16)) end
end, 0x0206CD84, "PerspectiveWEnd")

-- G3i_LookAt_ : les trois vecteurs pointés, puis la matrice rangée.
event.on_bus_exec(function()
  local sp = reg(13)
  write("L", emu.framecount(), hex(reg(14)), words(reg(0), 3), words(reg(1), 3),
    words(reg(2), 3), s32(reg(3)), hex(u32(sp)))
end, 0x0206CA14, "LookAt")
event.on_bus_exec(function()
  local out = reg(7)
  if out ~= 0 then write("l", emu.framecount(), hex(out), words(out, 12)) end
end, 0x0206CB98, "LookAtEnd")

-- GlbFlushP : ce qui part vers la puce, noté seulement quand cela change.
local flushes, last_sent = 0, nil
event.on_bus_exec(function()
  flushes = flushes + 1
  local sent = table.concat({ i32(GLB + 4), words(PROJ, 16), words(CAMERA, 12) }, ";")
  if sent ~= last_sent then
    write("G", emu.framecount(), hex(reg(14)), flushes, hex(u32(GLB + 0xFC)), sent)
    last_sent = sent
  end
end, 0x020A359C, "GlbFlushP")

-- Le bloc à la fin de chaque image.
event.onframeend(function()
  write("B", emu.framecount(), flushes, words(PROJ, 16), words(CAMERA, 12),
    words(0x020DE49C, 3), words(0x020DE4A8, 3), words(0x020DE4B4, 3))
  flushes = 0
  f:flush()
end)

SWEEP_ONLY = { "leg;leg001" }
SWEEP_LIST = "C:/hadron/traces/shots/sheets.txt"
SWEEP_OUT = "probe/"
dofile("C:/hadron/tools/bizhawk-lua/pickup_film.lua")
