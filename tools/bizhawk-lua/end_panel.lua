-- Phase 9, sous-étape 4 (EXP-041, palier C, pas C3a) : les panneaux de l'écran du bas pendant la
-- scène de fin (« BATTLE RESULTS », « TRY AGAIN? »). ROM USA. Lancé par l'assistant. Aucun appel
-- externe : tout est lu par le bus de l'ARM9.
--
-- Image : on filme l'imprimeur du bas (moteur 2D B) à chaque image, du verdict à la sortie de la
-- scène : ses réglages, ses couleurs, ses petits dessins (tuiles, cartes, sprites). Pour ne pas
-- remplir le disque, chaque zone de mémoire reçoit une empreinte à chaque image, et elle n'est
-- recopiée que si l'empreinte a changé (la première fois, toujours).
--
-- end_film.lua (scènes parfaite, touchee, defaite) avec ses propres touches après le KO :
--   victoires : rien pendant VICTORY_QUIET images, puis A toutes les 2 s ;
--   défaite   : la croix d'abord (DEFEAT_KEYS : appuis courts, puis tenus, pour le curseur et la
--               répétition), puis A toutes les 2 s.
--
-- Registres du moteur B : lisibles par le bus (DISPCNT, BGxCNT, WININ, WINOUT, BLDCNT, BLDALPHA,
-- MASTER_BRIGHT : probe2d.lua) ou guettés (les autres : défilements, affines de BG2 et BG3,
-- fenêtres, MOSAIC, BLDY ; un guet par demi-mot, largeur de l'écriture tirée de l'instruction,
-- comme probe2d.lua) ; un registre jamais écrit depuis le chargement se note 0.
-- Palettes étendues (banques H et I, invisibles par le bus) : recopiées seulement à la fin d'une
-- image où le jeu a écrit un VRAMCNT (seul moment où il peut les changer), et une fois au verdict ;
-- la banque passe un instant en mode LCDC, puis est remise telle quelle (seule écriture du script).
--
-- Sortie : traces/end_panel/end_panel.log (le dossier doit exister), champs séparés par « ; » :
--   #;scène;nom;image   #;KO;image   #;fin;nom;image   (et le journal d'end_film : L, F, W, H, A)
--   K;image;scène;pas;objet          entrée de la mise en scène (0x0200D684), objet scène (r0)
--   I;image;scène;touches            touches injectées après le KO (quand elles changent)
--   R;image;scène;registres          à la fin de chaque image, du verdict à la fin : les 0x70
--                                    octets du bloc 0x04001000 (lus, sinon guettés), en hexa
--   G;image;scène;VRAMCNT A..I       à chaque changement (hexa, 9 octets)
--   M;image;scène;zone;fichier       zone recopiée (empreinte changée) : oam (0x07000400, 1 Kio),
--                                    pal (0x05000400, 1 Kio : fonds puis sprites), bg
--                                    (0x06200000, 128 Kio), obj (0x06600000, 128 Kio),
--                                    extH / extI (palettes étendues, 32 / 16 Kio)
--   Z;image;scène;octets             l'objet scène, +0x2000 à +0x21FF, à chaque changement (hexa)
--   S;image;fichier                  capture (256 × 384, haut puis bas)
-- Moment : fin de l'image N (emu.framecount() = N) ; l'image N + 1 est dessinée avec cet état.
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" --fullscreen "--lua=C:/hadron/tools/bizhawk-lua/end_panel.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
-- PANEL_DIR, PANEL_QUIET, PANEL_SCENES, PANEL_SECONDS : posés par un script d'appel
-- (end_checks.lua) pour changer le dossier, l'attente avant A, les scènes, la durée.
local DIR = PANEL_DIR or "C:/hadron/traces/end_panel/"
local VICTORY_QUIET = PANEL_QUIET or 2100 -- images après le KO (35 s)
-- Défaite : { images après le KO, touche, durée en images }.
local DEFEAT_KEYS = {
  { 900, "Right", 1 }, { 960, "Left", 1 }, { 1020, "Right", 1 }, { 1080, "Up", 1 },
  { 1140, "Down", 1 }, { 1200, "Right", 90 }, { 1350, "Left", 90 },
}
local DEFEAT_QUIET = 1500

local out = assert(io.open(DIR .. "end_panel.log", "w"))
local scene_name = "?"
local verdict_at = nil
local steps = 0
local scene_obj = nil
local function hex(v, n) return string.format("%0" .. (n or 8) .. "X", (v or 0) & 0xFFFFFFFF) end
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function u8(a) return memory.read_u8(a, BUS) end
local function u16(a) return memory.read_u16_le(a, BUS) end
local function u32(a) return memory.read_u32_le(a, BUS) end

-- Les octets d'une zone, en chaîne (par morceaux : string.char a une limite d'arguments).
local function block(addr, len)
  local arr = memory.read_bytes_as_array(addr, len, BUS)
  local parts = {}
  for i = 1, #arr, 4096 do
    parts[#parts + 1] = string.char(table.unpack(arr, i, math.min(i + 4095, #arr)))
  end
  return table.concat(parts)
end
local function to_hex(s)
  return (s:gsub(".", function(c) return string.format("%02X", c:byte()) end))
end
local function save(path, data)
  local f = assert(io.open(path, "wb"))
  f:write(data)
  f:close()
end

-- Empreinte d'une zone : celle de BizHawk si elle existe, sinon les octets eux-mêmes.
local has_hash = pcall(function() return memory.hash_region(0x07000400, 4, BUS) end)
local function print_of(addr, len)
  if has_hash then return memory.hash_region(addr, len, BUS) end
  return block(addr, len)
end

-- Le verdict rangé (0x020E8410, comme end_film.lua) : début du relevé image par image.
event.on_bus_exec(function()
  if verdict_at == nil then verdict_at = emu.framecount() end
end, 0x020E8410, "PanelVerdict")

event.on_bus_exec(function()
  steps = steps + 1
  scene_obj = reg(0)
  out:write("K;", emu.framecount(), ";", scene_name, ";", steps, ";", hex(scene_obj), "\n")
end, 0x0200D684, "PanelStep")

-- Largeur d'une écriture, d'après l'instruction en cours (probe2d.lua).
local function width()
  local pc = reg(15) or 0
  if pc % 4 == 0 then
    local op = u32(pc - 8)
    if (op >> 28) ~= 0xF and ((op >> 20) & 1) == 0 then
      local cls = (op >> 25) & 7
      if cls == 2 or cls == 3 then return (((op >> 22) & 1) == 1) and 1 or 4 end
      if cls == 0 and (op & 0xF0) == 0xB0 then return 2 end
      if cls == 4 then return 4 end
    end
  end
  local t = u16(pc - 4)
  local top5, top7 = t >> 11, t >> 9
  if top5 == 0x0C or top5 == 0x12 or top5 == 0x18 or top7 == 0x28 then return 4 end
  if top5 == 0x10 or top7 == 0x29 then return 2 end
  if top5 == 0x0E or top7 == 0x2A then return 1 end
  return nil
end

-- Les registres guettés du moteur B : dernière valeur écrite, octet par octet.
local READABLE = { [0x00] = true, [0x02] = true, [0x08] = true, [0x0A] = true, [0x0C] = true,
  [0x0E] = true, [0x48] = true, [0x4A] = true, [0x50] = true, [0x52] = true, [0x6C] = true }
local shadow = {}
local self_writing = false
for off = 0x10, 0x54, 2 do
  if not READABLE[off] then
    event.on_bus_write(function(_, value)
      local w = width() or (((value or 0) > 0xFFFF) and 4 or 2)
      for i = 0, w - 1 do
        if off + i < 0x70 then shadow[off + i] = ((value or 0) >> (8 * i)) & 0xFF end
      end
    end, 0x04001000 + off, "PanelReg" .. hex(off, 2))
  end
end

-- Les VRAMCNT écrits : les palettes étendues ont pu changer.
local vram_written = false
for _, a in ipairs({ 0x04000240, 0x04000241, 0x04000242, 0x04000243, 0x04000244, 0x04000245,
    0x04000246, 0x04000248, 0x04000249 }) do
  event.on_bus_write(function()
    if not self_writing then vram_written = true end
  end, a, "PanelVram" .. hex(a))
end

local function regs_line()
  -- Les registres lisibles se lisent par demi-mot : lus octet par octet, BLDCNT, BLDALPHA et
  -- MASTER_BRIGHT rendent 0 (constaté au premier lancement).
  local s = {}
  for off = 0, 0x6E, 2 do
    local v
    if READABLE[off] then
      v = u16(0x04001000 + off)
    else
      v = (shadow[off] or 0) | ((shadow[off + 1] or 0) << 8)
    end
    s[#s + 1] = string.format("%02X%02X", v & 0xFF, v >> 8)
  end
  return table.concat(s)
end

-- Palettes étendues : H (palette étendue des fonds du bas, VRAMCNT mode 2) et I (des sprites du
-- bas, mode 3), lues en mode LCDC.
local EXT = {
  { n = "H", r = 0x04000248, mode = 2, size = 0x8000, lcdc = 0x06898000 },
  { n = "I", r = 0x04000249, mode = 3, size = 0x4000, lcdc = 0x068A0000 },
}
local function ext_palettes(n)
  for _, b in ipairs(EXT) do
    local cnt = u8(b.r)
    if cnt & 0x80 ~= 0 and cnt & 3 == b.mode then
      self_writing = true
      memory.write_u8(b.r, cnt & 0xF8, BUS)
      local data = block(b.lcdc, b.size)
      memory.write_u8(b.r, cnt, BUS)
      self_writing = false
      local file = DIR .. scene_name .. "_" .. n .. "_ext" .. b.n .. ".bin"
      save(file, data)
      out:write("M;", n, ";", scene_name, ";ext", b.n, ";", file, "\n")
    end
  end
end

local ZONES = {
  { name = "oam", addr = 0x07000400, len = 0x400 },
  { name = "pal", addr = 0x05000400, len = 0x400 },
  { name = "bg", addr = 0x06200000, len = 0x20000 },
  { name = "obj", addr = 0x06600000, len = 0x20000 },
}
local prints, last_regs, last_cnt, last_scene = {}, nil, nil, nil

-- Captures : chaque image pendant l'arrivée des panneaux, et après chaque touche de la défaite.
local key_frames = {}
local function every_frame(o, ko)
  if scene_name == "defaite" or scene_name == "egalite" then
    if o >= 150 and o <= 700 then return true end
  elseif o >= 480 and o <= 1100 then
    return true
  end
  for _, f in ipairs(key_frames) do
    if ko >= f and ko <= f + 40 then return true end
  end
  return false
end

local ko_frames = 0
event.onframeend(function()
  if verdict_at == nil then return end
  local n = emu.framecount()
  local o = n - verdict_at
  local r = regs_line()
  if r ~= last_regs then
    out:write("R;", n, ";", scene_name, ";", r, "\n")
    last_regs = r
  end
  local cnts = {}
  for a = 0x04000240, 0x04000249 do
    if a ~= 0x04000247 then cnts[#cnts + 1] = string.format("%02X", u8(a)) end
  end
  local c = table.concat(cnts, ";")
  if c ~= last_cnt then
    out:write("G;", n, ";", scene_name, ";", c, "\n")
    last_cnt = c
  end
  for _, z in ipairs(ZONES) do
    local p = print_of(z.addr, z.len)
    if p ~= prints[z.name] then
      prints[z.name] = p
      local file = DIR .. scene_name .. "_" .. n .. "_" .. z.name .. ".bin"
      save(file, block(z.addr, z.len))
      out:write("M;", n, ";", scene_name, ";", z.name, ";", file, "\n")
    end
  end
  if o == 0 or vram_written then ext_palettes(n) end
  vram_written = false
  if scene_obj then
    local z = block(scene_obj + 0x2000, 0x200)
    if z ~= last_scene then
      out:write("Z;", n, ";", scene_name, ";", to_hex(z), "\n")
      last_scene = z
    end
  end
  if every_frame(o, ko_frames) or o % 10 == 0 then
    local file = DIR .. scene_name .. "_" .. n .. ".png"
    client.screenshot(file)
    out:write("S;", n, ";", file, "\n")
  end
end)

-- Les touches après le KO (appelé par end_film.lua à chaque image de la fin).
local last_keys = nil
END_INPUT = function(name, frames)
  ko_frames = frames
  local keys = {}
  -- L'égalité montre aussi « TRY AGAIN? » (EXP-041, relevé 11) : mêmes touches.
  if name == "defaite" or name == "egalite" then
    for _, k in ipairs(DEFEAT_KEYS) do
      if frames >= k[1] and frames < k[1] + k[3] then keys[k[2]] = true end
      if frames == k[1] then key_frames[#key_frames + 1] = frames end
    end
    if frames >= DEFEAT_QUIET and (frames - DEFEAT_QUIET) % 120 == 0 then keys.A = true end
  elseif frames >= VICTORY_QUIET and (frames - VICTORY_QUIET) % 120 == 0 then
    keys.A = true
  end
  if keys.A then key_frames[#key_frames + 1] = frames end
  local names = {}
  for k in pairs(keys) do names[#names + 1] = k end
  table.sort(names)
  local s = table.concat(names, "+")
  if s ~= last_keys then
    out:write("I;", emu.framecount(), ";", name, ";", s, "\n")
    last_keys = s
  end
  return keys
end

END_SCENES = PANEL_SCENES or {
  { name = "parfaite", foe_hp = 1, our_hp = nil, mute = true },
  { name = "touchee", foe_hp = 1, our_hp = 999, mute = true },
  { name = "defaite", foe_hp = nil, our_hp = 1, mute = false },
}
local index = 0
local load = savestate.load
pcall(function()
  savestate.load = function(...)
    index = index + 1
    scene_name = END_SCENES[index] and END_SCENES[index].name or "?"
    verdict_at, steps, scene_obj, ko_frames = nil, 0, nil, 0
    prints, last_regs, last_cnt, last_scene, last_keys, key_frames = {}, nil, nil, nil, nil, {}
    shadow = {}
    local r = load(...)
    out:write("#;scène;", scene_name, ";", emu.framecount(), "\n")
    return r
  end
end)
local exit = client.exit
pcall(function()
  client.exit = function()
    out:close()
    exit()
  end
end)
END_SHOTS = false
END_SECONDS = PANEL_SECONDS or 50
END_LOG = PANEL_FILM or "../end_panel/end_panel_film.log"
dofile("C:/hadron/tools/bizhawk-lua/end_film.lua")
