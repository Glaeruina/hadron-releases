-- Phase 11, étape 11.3, Garage, G2 partie d5 (EXP-067) : la vitrine 3D de Customize (la scène
-- commune HubScene du Garage, G + 0xA9E4, en mode 7 : le Robo qui essaie les pièces, sous la
-- caméra de la vitrine, écran du haut pendant une liste). ROM USA. Lancé par l'assistant avec une
-- configuration de BizHawk à part (--config) : la sauvegarde du développeur n'est jamais touchée.
--
-- Image : battle_view.lua (Battle Data) recopié, accroché au Garage : la vitrine est la même
-- scène commune, seules l'entrée et la sortie changent.
--
-- Adresses [CRA][code lu, docs/re/systems/garage-customize.md, part-view.md] :
--   0x020E9588 GarageSceneRun ; 0x0210A8F0 GarageFrameUpdateLogic (r0 = G) ; 0x0204DE7C
--   GarageSceneShutdown ; 0x02004B28 HubSceneUpdate (r0 = la scène) ; scène +0x18BC → liens :
--   +4 le Robo (HiRobo), +0x18 le plateau, +0x1C la caméra ; scène +0x18C0 → la file de tâches.
--
-- Sortie (dossier <HADRON_OUT>, et son sous-dossier vram/ à créer avant) : garage_cus_view.log,
--   les lignes de battle_view.lua (Q, S, K, T, P, J, relevés de la puce) avec :
--   V;image;fiche        entrée dans GarageSceneRun
--   C;image;mode;mode de caméra du Garage (G + 0x130D0, +0x130D4)   début de chaque tour
--   E;image              GarageSceneShutdown
-- Variables : HADRON_OUT, HADRON_KEYS, HADRON_FRAMES, HADRON_SHOTS, HADRON_UNLOCK=1, HADRON_GPU
--   (images des relevés de la puce, virgules), HADRON_SERVER (le lecteur Python, un par émulateur),
--   HADRON_MATCH (un mot de la ligne de commande de cet émulateur, s'ils sont plusieurs).

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local unlock = os.getenv("HADRON_UNLOCK") == "1"
local LOG = DIR .. "garage_cus_view.log"
local ERR = DIR .. "garage_cus_view.err"
local VRAM = DIR .. "vram"

GPU3D_SERVER = os.getenv("HADRON_SERVER") or "C:/hadron/traces/bizhawk/gpu3d"
-- HADRON_MATCH : un mot propre à la ligne de commande de cet émulateur (par exemple le dossier de
-- sa configuration) quand deux tournent ce script en même temps.
GPU3D_MATCH = os.getenv("HADRON_MATCH") or "garage_cus_view.lua"
dofile("C:/hadron/tools/bizhawk-lua/gpu3d.lua")

local pending = {}
local function w(...) pending[#pending + 1] = table.concat({ ... }, ";") end
local function flush()
  local f = assert(io.open(LOG, "a"))
  if #pending > 0 then f:write(table.concat(pending, "\n"), "\n") end
  f:close()
  pending = {}
end
do
  local f = assert(io.open(LOG, "w"))
  f:close()
end

local base = emu.framecount()
local gpu_at = {}
for n in (os.getenv("HADRON_GPU") or ""):gmatch("%d+") do gpu_at[base + tonumber(n)] = true end
w("#", "départ", base, "déblocage", unlock and 1 or 0)

-- Le déblocage de garage_film.lua (le même que battle_data_film.lua) : 0x0F sur chaque octet non nul de la table des pièces
-- possédées du mode histoire.
local OWNED = 0x020CB5CC
if unlock then
  for k = 0, 0x131 do
    local v = memory.read_u8(OWNED + k, BUS)
    if v ~= 0 then memory.write_u8(OWNED + k, v | 0x0F, BUS) end
  end
end
-- G4 : HADRON_LOCKED=1, les pièces non possédées de garage_film.lua dans Garage 1 et 2 (mémoire
-- de l'émulateur seulement).
if os.getenv("HADRON_LOCKED") == "1" then
  local function put(slot, field, name)
    local a = 0x020CC010 + slot * 0x3D0 + field
    for k = 0, 7 do memory.write_u8(a + k, k < #name and name:byte(k + 1) or 0, BUS) end
  end
  put(1, 4, "SF_01")
  put(1, 0xC, "gun049")
  for field, name in pairs({ [4] = "SF_01", [0xC] = "gun049", [0x14] = "bomb044", [0x1C] = "pod041",
    [0x24] = "leg015" }) do put(2, field, name) end
end

-- G6 : HADRON_DIORAMAS=1, tous les dioramas possédés sauf les décors internes (DIO_*), comme
-- garage_film.lua (mémoire de l'émulateur seulement).
if os.getenv("HADRON_DIORAMAS") == "1" then
  for k = 0, 61 do
    local p, s = memory.read_u32_le(0x020C2A70 + 20 * k, BUS), ""
    for i = 0, 15 do
      local c = memory.read_u8(p + i, BUS)
      if c == 0 then break end
      s = s .. string.char(c)
    end
    if s:sub(1, 4) ~= "DIO_" then
      memory.write_u8(0x020CB511 + k, 0x0F, BUS)
      memory.write_u8(0x020CB511 + 62 + k, 1, BUS)
    end
  end
end

-- G5 : HADRON_CLOTHS=1, les chiffons de garage_film.lua (un Super usé à 340, deux Dirty).
if os.getenv("HADRON_CLOTHS") == "1" then
  local GAME = 0x020CB4E8
  for item, count in pairs({ [5] = 1, [6] = 2 }) do
    memory.write_u8(GAME + 0xA5 + item, 0x0F, BUS)
    memory.write_u8(GAME + 0xA5 + 0x1E + item, count, BUS)
  end
  memory.write_s32_le(GAME + 0x2E84, 340, BUS)
end

local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function hex(v) return string.format("%X", v) end
local function ram(p) return p >= 0x02000000 and p < 0x02400000 end

local inside, scene = false, nil
event.on_bus_exec(function()
  -- G3 : le combat (ov002) se charge à la même adresse que le Garage (ov000) ; seule
  -- l'instruction du Garage ouvre une séance.
  if u32(0x020E9588) ~= 0xE92D4FF0 then return end
  inside = true
  w("V", emu.framecount() - base, hex(emu.getregister("ARM9 r0")))
end, 0x020E9588, "GarageCusViewRun")

-- Le tour du Garage : C;image;mode de la caméra du Garage (contrôleur G + 0x130D0 : +0, +4).
local garage = nil
event.on_bus_exec(function()
  if not inside then return end
  local g = emu.getregister("ARM9 r0")
  garage = g
  w("C", emu.framecount() - base, s32(g + 0x130D0), s32(g + 0x130D4))
  -- G6 : GF;image;drapeaux de la maquette (G + 0xF018);4 × (drapeaux, image) de ses lecteurs
  -- (+0x9C, pas 0x10 : l'image derrière le pointeur +0) ; puis le début (8 octets, texte) des
  -- 5 fiches du Robo du Garage (pointeurs G + 0xC430 + 0x54 à + 0x64).
  local m = g + 0xF018
  local row = { "GF", emu.framecount() - base, hex(u32(m)) }
  for k = 0, 3 do
    local p = m + 0x9C + 0x10 * k
    local f = u32(p)
    row[#row + 1] = hex(u32(p + 4))
    row[#row + 1] = ram(f) and s32(f) or -1
  end
  for k = 0, 4 do
    local s, sheet = "", u32(g + 0xC430 + 0x54 + 4 * k)
    for i = 0, 7 do
      local c = ram(sheet) and memory.read_u8(sheet + i, BUS) or 0
      if c < 0x20 or c > 0x7E or c == 0x3B then break end
      s = s .. string.char(c)
    end
    row[#row + 1] = s
  end
  w(table.unpack(row))
end, 0x0210A8F0, "GarageCusViewTour")

event.on_bus_exec(function()
  if not inside then return end
  scene = emu.getregister("ARM9 r0")
  local q = u32(scene + 0x18C0)
  local row = { "Q", emu.framecount() - base, hex(scene), s32(scene + 4), s32(scene + 8),
    s32(scene + 0x10), s32(scene + 0x1900), s32(scene + 0x18C4), s32(q), s32(q + 4), s32(q + 8) }
  for k = 0, 7 do row[#row + 1] = hex(u32(q + 0xC + 8 * k)) end
  w(table.unpack(row))
  local robo = u32(u32(scene + 0x18BC) + 4)
  if ram(robo) then
    local s = { "S", emu.framecount() - base }
    for k = 0, 4 do s[#s + 1] = s32(robo + 4 * k) end
    s[#s + 1] = hex(u32(robo + 0x2BBC))
    s[#s + 1] = s32(robo + 0x2B94)
    for k = 0, 4 do s[#s + 1] = s32(robo + 0x2B74 + 4 * k) end
    s[#s + 1] = hex(u32(robo + 0x2BAC))
    w(table.unpack(s))
  end
end, 0x02004B28, "GarageCusViewHub")

event.on_bus_exec(function()
  inside = false
  w("E", emu.framecount() - base)
end, 0x0204DE7C, "GarageCusViewEnd")

-- G5 : l'établi (G + 0xF794, actif +0x54) ; ses liens (+0x32D4) : +4 le Robo, +0x1C la caméra.
--   B;image;comme K (la caméra de l'établi)      à chaque fin d'image où il est actif
--   A;image;place du Robo (+0x272C), décalage (+0x2B88)
--   I;image;os;12 mots de sa matrice de dessin (+0x6C + 0x1F0 os + 0xB8)   aux images relevées
local function brush_links()
  if not (inside and garage) then return nil end
  local b = garage + 0xF794
  if s32(b + 0x54) == 0 then return nil end
  local links = u32(b + 0x32D4)
  if not ram(links) then return nil end
  return links
end

event.onframeend(function()
  local n = emu.framecount()
  local links = brush_links()
  if links then
    local cam, robo = u32(links + 0x1C), u32(links + 4)
    if ram(cam) then
      local row = { "B", n - base, hex(u32(cam)) }
      for k = 0, 8 do row[#row + 1] = s32(cam + 4 + 4 * k) end
      row[#row + 1] = s32(cam + 0x4C)
      for k = 0, 3 do row[#row + 1] = memory.read_u16_le(cam + 0x50 + 2 * k, BUS) end
      for k = 0, 3 do row[#row + 1] = s32(cam + 0x58 + 4 * k) end
      w(table.unpack(row))
    end
    if ram(robo) then
      local row = { "A", n - base }
      for k = 0, 2 do row[#row + 1] = s32(robo + 0x272C + 4 * k) end
      for k = 0, 2 do row[#row + 1] = s32(robo + 0x2B88 + 4 * k) end
      w(table.unpack(row))
      if gpu_at[n] then
        for j = 0, 19 do
          local r = { "I", n - base, j }
          for k = 0, 11 do r[#r + 1] = s32(robo + 0x6C + 0x1F0 * j + 0xB8 + 4 * k) end
          w(table.unpack(r))
        end
      end
    end
  end
  if inside and scene then
    local links = u32(scene + 0x18BC)
    local robo, cam = u32(links + 4), u32(links + 0x1C)
    if ram(cam) then
      local row = { "K", n - base, hex(u32(cam)) }
      for k = 0, 8 do row[#row + 1] = s32(cam + 4 + 4 * k) end
      row[#row + 1] = s32(cam + 0x4C)
      for k = 0, 3 do row[#row + 1] = memory.read_u16_le(cam + 0x50 + 2 * k, BUS) end
      for k = 0, 3 do row[#row + 1] = s32(cam + 0x58 + 4 * k) end
      w(table.unpack(row))
    end
    local tt = u32(links + 0x18)
    if ram(tt) then
      -- Le plateau tournant (arènes) : drapeaux, angle (+6), ses 4 lecteurs (+0x60 +0x70
      -- +0x80 +0x90 : image, drapeaux, longueur).
      local row = { "T", n - base, hex(u32(tt)), memory.read_u16_le(tt + 6, BUS) }
      for _, off in ipairs({ 0x60, 0x70, 0x80, 0x90 }) do
        local obj = u32(tt + off)
        row[#row + 1] = ram(obj) and s32(obj) or 0
        row[#row + 1] = hex(u32(tt + off + 4))
        row[#row + 1] = s32(tt + off + 8)
      end
      w(table.unpack(row))
    end
    if ram(robo) then
      local row = { "P", n - base }
      for k = 0, 2 do row[#row + 1] = s32(robo + 0x272C + 4 * k) end
      for k = 0, 2 do row[#row + 1] = s32(robo + 0x2B88 + 4 * k) end
      for k = 0, 4 do
        local p = robo + 0x293C + 0x10 * k
        local obj = u32(p)
        row[#row + 1] = ram(obj) and s32(obj) or 0
        row[#row + 1] = hex(u32(p + 4))
        row[#row + 1] = s32(p + 8)
        row[#row + 1] = s32(p + 12)
      end
      w(table.unpack(row))
    end
  end
  if gpu_at[n] then
    gpu_at[n] = nil
    if inside and scene then
      local robo = u32(u32(scene + 0x18BC) + 4)
      if ram(robo) then
        for j = 0, 19 do
          local row = { "J", n - base, j }
          for k = 0, 11 do row[#row + 1] = s32(robo + 0x6C + 0x1F0 * j + 0xB8 + 4 * k) end
          w(table.unpack(row))
        end
      end
    end
    -- G6 (Diorama) : l'état du Garage à l'image relevée, en hexa : GD la pose (G + 0xFC, 0x160
    -- octets), GM la maquette (G + 0xF018, 0x140), GK la caméra (G + 0x130D0, 0x80) ; GR la place
    -- et le décalage du Robo du Garage (G + 0xC430 : +0x272C, +0x2B88) ; GJ ses 20 matrices de
    -- dessin ; GA le mot [0x02118010] + 4 (le mode transparent de la maquette).
    if garage then
      local function raw(tag, a, len)
        local t = {}
        for k = 0, len - 1 do t[#t + 1] = string.format("%02X", memory.read_u8(a + k, BUS)) end
        w(tag, n - base, table.concat(t))
      end
      raw("GD", garage + 0xFC, 0x160)
      raw("GM", garage + 0xF018, 0x140)
      raw("GK", garage + 0x130D0, 0x80)
      local robo = garage + 0xC430
      local row = { "GR", n - base }
      for k = 0, 2 do row[#row + 1] = s32(robo + 0x272C + 4 * k) end
      for k = 0, 2 do row[#row + 1] = s32(robo + 0x2B88 + 4 * k) end
      w(table.unpack(row))
      for j = 0, 19 do
        local r = { "GJ", n - base, j }
        for k = 0, 11 do r[#r + 1] = s32(robo + 0x6C + 0x1F0 * j + 0xB8 + 4 * k) end
        w(table.unpack(r))
      end
      local g = u32(0x02118010)
      w("GA", n - base, ram(g) and s32(g + 4) or -1)
    end
    w("#", "relevé", n - base)
    flush()
    if not gpu3d_read("full", LOG, n - base, ERR, VRAM) then w("#", "erreur Python", n - base) end
  end
end, "GarageCusViewFrame")

local exit = client.exit
client.exit = function()
  flush()
  gpu3d_stop()
  exit()
end

dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
