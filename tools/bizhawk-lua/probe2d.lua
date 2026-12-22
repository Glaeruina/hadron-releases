-- Phase 9, sous-étapes 3 + 4, palier A : l'état des deux moteurs 2D du jeu, relevé pour notre
-- futur moteur 2D logiciel (palier B : données 2D du jeu + notre image 3D → l'écran entier).
-- ROM USA. Lancé par l'assistant. Aucun appel externe : tout est lu par le bus de l'ARM9.
--
-- Image : l'écran de la DS est un mille-feuille posé par deux « imprimeurs » 2D (moteur A,
-- moteur B). On photographie, pour quelques images du film des jambes Standard, tout ce que
-- chacun a sous la main : ses réglages (registres), ses couleurs (palettes), ses petits
-- dessins (tuiles, cartes, sprites), et l'écran obtenu.
--
-- Film : celui de raster_probe.lua (pickup_film.lua en mode balayage, fiche leg;leg001), tourné
-- dans l'arène de test puis, avec l'option ARENAS, dans stage030 (rue) et stage009 (lave).
-- Images N relevées (PROBE2D_AT, par scène) : celles de raster_probe (4440 repos, 4466 marche,
-- 4524 montée du saut, 4604 airdash, 4734 fin de chute), décalées de +14 dans stage030 et de
-- +1009 dans stage009 (même moment du film).
--
-- Moment du relevé : à la fin de l'image N (emu.framecount() = N). Dans BizHawk, une image se
-- termine à VCOUNT = 262 (fin du VBlank) `[DS][CONFIRMÉ, pilote du palier A]` : les lignes 0 à
-- 191 de l'image N + 1 sont donc dessinées avec l'état de la fin de N (le jeu écrit ses
-- registres 2D au début du VBlank, VCOUNT 192 à 200). Capture = fin de l'image N + 1.
-- À la fin de N + 1, la mémoire 2D est relue et comparée (fichier next.txt) : une différence
-- signale une écriture pendant l'affichage, ou les réglages de l'image suivante.
--
-- Registres : lisibles par le bus (melonDS les rend) : DISPCNT, BGxCNT, WININ, WINOUT, BLDCNT,
-- BLDALPHA, MASTER_BRIGHT, DISP3DCNT, DISPCAPCNT, VRAMCNT, POWCNT1. Les autres (défilements,
-- affines, fenêtres WINxH/V, MOSAIC, BLDY) se lisent 0 : ils sont **guettés** (un guet
-- d'écriture par demi-mot, 0x04000000–0x0400006F et 0x04001000–0x0400106F ; largeur de
-- l'écriture tirée de l'instruction qui écrit, ARM ou Thumb) et on garde la dernière valeur
-- écrite depuis le dernier chargement de la sauvegarde d'état (« inconnu » sinon).
-- Palettes étendues (banques en mode « extended palette », invisibles par le bus) : à la fin de
-- N, la banque est passée un instant en mode LCDC (VRAMCNT, MST = 0), lue à son adresse LCDC,
-- puis remise telle quelle avant l'image suivante (seule écriture du script ; la capture et le
-- film doivent rester identiques à ceux de raster_probe et arena_shots).
--
-- Sortie (les dossiers traces/probe2d/<scène>_<N>/ doivent exister : Lua n'en crée pas) :
--   traces/probe2d/<scène>.log           le film (identique à traces/shots/<scène>.log)
--   traces/probe2d/probe2d.log           journal commun, champs séparés par « ; » :
--     #;chargement;image                  chargement d'une sauvegarde d'état (guets remis à zéro)
--     #;relevé;scène;N                    un relevé
--     M;scène;image;VCOUNT;adresse;valeur;largeur;PC   écriture d'un registre 2D pendant les
--                                         lignes visibles (VCOUNT < 192), pendant le film
--     X;scène;image;VCOUNT;canal;SAD;DAD;CNT   DMA lancé pendant le film vers les registres 2D,
--                                         les palettes, la mémoire vidéo ou l'OAM, ou en mode
--                                         H-blank / affichage (bits 27 à 29 de CNT = 2, 3, 4)
--     C;scène;adresse;écritures;VCOUNT min;VCOUNT max   bilan des écritures pendant le film
--                                         (registres 2D, et sentinelles : 8 mots des palettes
--                                         et de l'OAM, lignes M aussi)
--     #;durée;secondes
--   traces/probe2d/<scène>_<N>/
--     etat.txt   l'état à la fin de N :
--       #;probe2d;scène;N;capture N + 1;VCOUNT à la fin de N
--       G;POWCNT1;valeur      (bit 15 = 1 : moteur A sur l'écran du haut)
--       G;VRAMCNT;A..I (hex, 0x04000247 = WRAMCNT sauté)
--       V;banque;VRAMCNT;rôle;adresse ARM9 (ou -);taille
--       D;canal;SAD;DAD;CNT   (DMA, lus par le bus)
--       R;moteur;décalage;nom;valeur (16 bits);source;image;VCOUNT;PC;largeur
--         source : lu (bus), guetté (dernière écriture), lu=guetté, lu≠guetté:<guetté>, inconnu
--       F;fichier;adresse ARM9;taille;contenu
--     regs_A.bin, regs_B.bin   0x70 octets : registres 0x04000000 (A) / 0x04001000 (B) + 0..0x6F
--                              (lus, sinon guettés, 0 si inconnus ; petit-boutiste)
--     pal.bin    0x05000000, 2 Kio (BG A 0x000, OBJ A 0x200, BG B 0x400, OBJ B 0x600)
--     oam.bin    0x07000000, 2 Kio (A 0x000, B 0x400)
--     bg_a.bin, obj_a.bin, bg_b.bin, obj_b.bin   0x06000000, 0x06400000, 0x06200000, 0x06600000,
--                              sur l'étendue réellement affectée (lignes V)
--     extpal_<banque>.bin      palette étendue (banque lue en mode LCDC), si une banque l'est
--     next.txt   comparaison à la fin de N + 1 :
--       Δ;fichier;octets différents;premier décalage (hex)   (et <fichier>_next.bin)
--       r;moteur;décalage;nom;valeur N;valeur N + 1
--     shot.png   capture de l'image N + 1 (256 × 384 : haut puis bas)
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" --fullscreen "--lua=C:/hadron/tools/bizhawk-lua/probe2d.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
-- PROBE2D_DIR, PROBE2D_LIBRARY (Phase 11, EXP-064) : un autre dossier, et la sonde seule (sans
-- son film) pour un autre script qui pose FILM_SCENE et PROBE2D_AT puis joue lui-même.
local DIR = PROBE2D_DIR or "C:/hadron/traces/probe2d/"
local AT = PROBE2D_AT or {
  ["leg_leg001"] = { 4440, 4466, 4524, 4604, 4734 },
  ["leg_leg001_stage030"] = { 4454, 4480, 4538, 4618, 4748 },
  ["leg_leg001_stage009"] = { 5449, 5475, 5533, 5613, 5743 },
}
local t_start = os.clock()

local function hex(v, n) return string.format("%0" .. (n or 1) .. "X", (v or 0) & 0xFFFFFFFF) end
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function u8(a) return memory.read_u8(a, BUS) end
local function u16(a) return memory.read_u16_le(a, BUS) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function vcount() return u16(0x04000006) end

local glog = assert(io.open(DIR .. "probe2d.log", "w"))
local function gw(...) glog:write(table.concat({ ... }, ";"), "\n"); glog:flush() end

-- Noms des registres (décalage dans le bloc du moteur).
local NAMES = {
  [0x00] = "DISPCNT_L", [0x02] = "DISPCNT_H", [0x08] = "BG0CNT", [0x0A] = "BG1CNT",
  [0x0C] = "BG2CNT", [0x0E] = "BG3CNT", [0x10] = "BG0HOFS", [0x12] = "BG0VOFS",
  [0x14] = "BG1HOFS", [0x16] = "BG1VOFS", [0x18] = "BG2HOFS", [0x1A] = "BG2VOFS",
  [0x1C] = "BG3HOFS", [0x1E] = "BG3VOFS", [0x20] = "BG2PA", [0x22] = "BG2PB", [0x24] = "BG2PC",
  [0x26] = "BG2PD", [0x28] = "BG2X_L", [0x2A] = "BG2X_H", [0x2C] = "BG2Y_L", [0x2E] = "BG2Y_H",
  [0x30] = "BG3PA", [0x32] = "BG3PB", [0x34] = "BG3PC", [0x36] = "BG3PD", [0x38] = "BG3X_L",
  [0x3A] = "BG3X_H", [0x3C] = "BG3Y_L", [0x3E] = "BG3Y_H", [0x40] = "WIN0H", [0x42] = "WIN1H",
  [0x44] = "WIN0V", [0x46] = "WIN1V", [0x48] = "WININ", [0x4A] = "WINOUT", [0x4C] = "MOSAIC",
  [0x50] = "BLDCNT", [0x52] = "BLDALPHA", [0x54] = "BLDY", [0x60] = "DISP3DCNT",
  [0x64] = "DISPCAPCNT_L", [0x66] = "DISPCAPCNT_H", [0x6C] = "MASTER_BRIGHT",
}
-- Lisibles par le bus (vérifié au pilote : les autres se lisent 0).
local READABLE = { [0x00] = true, [0x02] = true, [0x08] = true, [0x0A] = true, [0x0C] = true,
  [0x0E] = true, [0x48] = true, [0x4A] = true, [0x50] = true, [0x52] = true, [0x6C] = true }
local READABLE_A = { [0x60] = true, [0x62] = true, [0x64] = true, [0x66] = true }
local ENGINES = { { name = "A", base = 0x04000000 }, { name = "B", base = 0x04001000 } }

-- Les guets : dernière valeur écrite, octet par octet, depuis le dernier chargement.
local shadow, known, info = {}, {}, {}
local function reset()
  for _, e in ipairs(ENGINES) do shadow[e.name], known[e.name], info[e.name] = {}, {}, {} end
end
reset()
local okload = pcall(event.onloadstate, function()
  reset()
  gw("#", "chargement", emu.framecount())
end, "Probe2dLoad")
if not okload then
  -- Repli : envelopper savestate.load (pickup_film.lua l'appelle avant chaque scène).
  local load = savestate.load
  savestate.load = function(...)
    local r = load(...)
    reset()
    gw("#", "chargement (repli)", emu.framecount())
    return r
  end
end

-- Largeur d'une écriture, d'après l'instruction en cours (r15 = instruction + 8 en ARM,
-- + 4 en Thumb). nil si l'instruction n'est pas reconnue.
local function width()
  local pc = reg(15) or 0
  if pc % 4 == 0 then
    local op = u32(pc - 8)
    if (op >> 28) ~= 0xF and ((op >> 20) & 1) == 0 then
      local cls = (op >> 25) & 7
      if cls == 2 or cls == 3 then return (((op >> 22) & 1) == 1) and 1 or 4, pc - 8 end
      if cls == 0 and (op & 0xF0) == 0xB0 then return 2, pc - 8 end
      if cls == 4 then return 4, pc - 8 end
    end
  end
  local t = u16(pc - 4)
  local top5, top7 = t >> 11, t >> 9
  if top5 == 0x0C or top5 == 0x12 or top5 == 0x18 or top7 == 0x28 then return 4, pc - 4 end
  if top5 == 0x10 or top7 == 0x29 then return 2, pc - 4 end
  if top5 == 0x0E or top7 == 0x2A then return 1, pc - 4 end
  return nil, pc
end

local self_writing = false
-- Les noms des guets posés, pour les retirer (PROBE2D_WINDOWS, plus bas).
local hook_names = {}
local function keep(name) hook_names[#hook_names + 1] = name; return name end
local film_counts = {}
local function hook2d(engine, off)
  local addr = engine.base + off
  event.on_bus_write(function(_, value)
    if self_writing then return end
    local w, pc = width()
    local guessed = false
    if w == nil then w, guessed = ((value or 0) > 0xFFFF) and 4 or 2, true end
    local v = value or 0
    local frame, vc = emu.framecount(), vcount()
    for i = 0, w - 1 do
      local o = off + i
      if o < 0x70 then
        shadow[engine.name][o] = (v >> (8 * i)) & 0xFF
        known[engine.name][o] = true
      end
    end
    for o = off, off + w - 1, 2 do
      if o < 0x70 then
        info[engine.name][o] = { frame, vc, pc, w .. (guessed and "?" or "") }
      end
    end
    if FILM_SCENE then
      local c = film_counts[addr]
      if c == nil then c = { 0, 999, -1 }; film_counts[addr] = c end
      c[1] = c[1] + 1
      if vc < c[2] then c[2] = vc end
      if vc > c[3] then c[3] = vc end
      if vc < 192 then
        gw("M", FILM_SCENE, frame, vc, hex(addr, 8), hex(v), w .. (guessed and "?" or ""), hex(pc, 8))
      end
    end
  end, addr, keep("P2d" .. engine.name .. hex(off, 2)))
end
local function install()
for off = 0x00, 0x54, 2 do
  if off ~= 0x04 and off ~= 0x06 then
    hook2d(ENGINES[1], off)
    hook2d(ENGINES[2], off)
  end
end
for _, off in ipairs({ 0x60, 0x62, 0x64, 0x66, 0x6C }) do hook2d(ENGINES[1], off) end
hook2d(ENGINES[2], 0x6C)

-- Sentinelles : quelques mots des palettes et de l'OAM (début de chaque zone, et les entrées
-- 40 de l'OAM A et 4 de l'OAM B, celles du HUD) ; seulement le bilan C et les lignes M.
for _, addr in ipairs({ 0x05000000, 0x05000200, 0x05000400, 0x05000600, 0x07000000, 0x07000140,
    0x07000400, 0x07000420 }) do
  event.on_bus_write(function(_, value)
    if self_writing or not FILM_SCENE then return end
    local frame, vc = emu.framecount(), vcount()
    local c = film_counts[addr]
    if c == nil then c = { 0, 999, -1 }; film_counts[addr] = c end
    c[1] = c[1] + 1
    if vc < c[2] then c[2] = vc end
    if vc > c[3] then c[3] = vc end
    if vc < 192 then
      local w, pc = width()
      gw("M", FILM_SCENE, frame, vc, hex(addr, 8), hex(value), tostring(w), hex(pc, 8))
    end
  end, addr, keep("P2dMem" .. hex(addr, 8)))
end

-- Les DMA : lancement vers la 2D, ou en mode H-blank / affichage.
for k = 0, 3 do
  local cnt_addr = 0x040000B8 + 12 * k
  for _, half in ipairs({ 0, 2 }) do
    event.on_bus_write(function(_, value)
      if self_writing or not FILM_SCENE then return end
      local w = width() or 4
      local cnt
      if half == 0 and w == 4 then cnt = value or 0
      elseif half == 2 and w == 2 then cnt = (value or 0) << 16
      else return end
      if (cnt >> 31) & 1 == 0 then return end
      local sad, dad = u32(0x040000B0 + 12 * k), u32(0x040000B4 + 12 * k)
      local mode = (cnt >> 27) & 7
      local to2d = (dad >= 0x04000000 and dad < 0x04000070) or (dad >= 0x04001000 and dad < 0x04001070)
        or (dad >= 0x05000000 and dad < 0x08000000)
      if to2d or mode == 2 or mode == 3 or mode == 4 then
        gw("X", FILM_SCENE, emu.framecount(), vcount(), k, hex(sad, 8), hex(dad, 8), hex(cnt, 8))
      end
    end, cnt_addr + half, keep("P2dDma" .. k .. half))
  end
end

end -- install
-- PROBE2D_WINDOWS (12.5, l'arcade, 2026-12-08 : ne payer les guets que près des images
-- relevées) : { { de, à }, … } en images de l'émulateur ; les guets ne sont posés qu'à la fin
-- de l'image « de » et retirés à la fin de l'image « à ». Sans cette table : posés pour tout le
-- film. Un registre écrit avant la fenêtre se lit « inconnu » : ouvrir la fenêtre avant
-- l'ouverture de l'écran relevé.
local installed = false
local function watch(on)
  if on == installed then return end
  installed = on
  if on then install() return end
  for _, name in ipairs(hook_names) do event.unregisterbyname(name) end
  hook_names = {}
end
if not PROBE2D_WINDOWS then watch(true) end

-- La mémoire vidéo : rôle de chaque banque (GBATEK), étendue des quatre zones des moteurs.
local BANKS = {
  { n = "A", r = 0x04000240, size = 0x20000, lcdc = 0x06800000 },
  { n = "B", r = 0x04000241, size = 0x20000, lcdc = 0x06820000 },
  { n = "C", r = 0x04000242, size = 0x20000, lcdc = 0x06840000 },
  { n = "D", r = 0x04000243, size = 0x20000, lcdc = 0x06860000 },
  { n = "E", r = 0x04000244, size = 0x10000, lcdc = 0x06880000 },
  { n = "F", r = 0x04000245, size = 0x4000, lcdc = 0x06890000 },
  { n = "G", r = 0x04000246, size = 0x4000, lcdc = 0x06894000 },
  { n = "H", r = 0x04000248, size = 0x8000, lcdc = 0x06898000 },
  { n = "I", r = 0x04000249, size = 0x4000, lcdc = 0x068A0000 },
}
-- (rôle, adresse ARM9 ou nil) d'une banque selon son VRAMCNT.
local function role(b, cnt)
  if cnt & 0x80 == 0 then return "coupée", nil end
  local ofs = (cnt >> 3) & 3
  local n = b.n
  if n == "A" or n == "B" then
    local m = cnt & 3
    if m == 0 then return "LCDC", b.lcdc end
    if m == 1 then return "BG-A", 0x06000000 + 0x20000 * ofs end
    if m == 2 then return "OBJ-A", 0x06400000 + 0x20000 * (ofs & 1) end
    return "texture" .. ofs, nil
  elseif n == "C" or n == "D" then
    local m = cnt & 7
    if m == 0 then return "LCDC", b.lcdc end
    if m == 1 then return "BG-A", 0x06000000 + 0x20000 * ofs end
    if m == 2 then return "ARM7", nil end
    if m == 3 then return "texture" .. ofs, nil end
    if m == 4 then
      if n == "C" then return "BG-B", 0x06200000 end
      return "OBJ-B", 0x06600000
    end
  elseif n == "E" then
    local m = cnt & 7
    if m == 0 then return "LCDC", b.lcdc end
    if m == 1 then return "BG-A", 0x06000000 end
    if m == 2 then return "OBJ-A", 0x06400000 end
    if m == 3 then return "palette de texture", nil end
    if m == 4 then return "palette étendue BG-A", nil end
  elseif n == "F" or n == "G" then
    local m = cnt & 7
    local d = 0x4000 * (ofs & 1) + 0x10000 * (ofs >> 1)
    if m == 0 then return "LCDC", b.lcdc end
    if m == 1 then return "BG-A", 0x06000000 + d end
    if m == 2 then return "OBJ-A", 0x06400000 + d end
    if m == 3 then return "palette de texture", nil end
    if m == 4 then return "palette étendue BG-A (fentes " .. 2 * (ofs & 1) .. "-" .. 2 * (ofs & 1) + 1 .. ")", nil end
    if m == 5 then return "palette étendue OBJ-A", nil end
  elseif n == "H" then
    local m = cnt & 3
    if m == 0 then return "LCDC", b.lcdc end
    if m == 1 then return "BG-B", 0x06200000 end
    if m == 2 then return "palette étendue BG-B", nil end
  elseif n == "I" then
    local m = cnt & 3
    if m == 0 then return "LCDC", b.lcdc end
    if m == 1 then return "BG-B", 0x06208000 end
    if m == 2 then return "OBJ-B", 0x06600000 end
    if m == 3 then return "palette étendue OBJ-B", nil end
  end
  return "réservé", nil
end
local ZONES = {
  { file = "bg_a.bin", role = "BG-A", base = 0x06000000 },
  { file = "obj_a.bin", role = "OBJ-A", base = 0x06400000 },
  { file = "bg_b.bin", role = "BG-B", base = 0x06200000 },
  { file = "obj_b.bin", role = "OBJ-B", base = 0x06600000 },
}

local function block(addr, len)
  if len <= 0 then return "" end
  local arr = memory.read_bytes_as_array(addr, len, BUS)
  local parts = {}
  for i = 1, #arr, 4096 do
    parts[#parts + 1] = string.char(table.unpack(arr, i, math.min(i + 4095, #arr)))
  end
  return table.concat(parts)
end
local function save(path, data)
  local f = io.open(path, "wb")
  if f == nil then gw("#", "erreur", "écriture impossible", path); return false end
  f:write(data)
  f:close()
  return true
end

-- Les registres d'un moteur : texte (lignes R) et binaire (0x70 octets).
local function engine_regs(e, lines)
  local bytes = {}
  for o = 0, 0x6F do bytes[o] = 0 end
  for off = 0, 0x6E, 2 do
    local name = NAMES[off]
    local readable = READABLE[off] or (e.name == "A" and READABLE_A[off])
    local k = known[e.name]
    local have = k[off] or k[off + 1]
    local sv = (shadow[e.name][off] or 0) | ((shadow[e.name][off + 1] or 0) << 8)
    local value, source
    if readable then
      value = u16(e.base + off)
      if not have then source = "lu"
      elseif value == sv then source = "lu=guetté"
      else source = "lu≠guetté:" .. hex(sv, 4) end
    elseif have then
      value, source = sv, "guetté"
    else
      value, source = 0, "inconnu"
    end
    bytes[off], bytes[off + 1] = value & 0xFF, (value >> 8) & 0xFF
    if name and (e.name == "A" or off < 0x60 or off == 0x6C) then
      local i = info[e.name][off] or { "-", "-", nil, "-" }
      lines[#lines + 1] = table.concat({ "R", e.name, hex(off, 2), name, hex(value, 4), source,
        i[1], i[2], i[3] and hex(i[3], 8) or "-", i[4] }, ";")
    end
  end
  local s = {}
  for o = 0, 0x6F do s[#s + 1] = string.char(bytes[o]) end
  return table.concat(s)
end

-- Les zones de mémoire d'un relevé : { fichier = { adresse, taille, contenu, données } }.
local function memories(lines)
  local out = {}
  local function add(file, addr, len, what)
    out[#out + 1] = { file = file, addr = addr, len = len, data = block(addr, len) }
    lines[#lines + 1] = table.concat({ "F", file, hex(addr, 8), hex(len), what }, ";")
  end
  add("pal.bin", 0x05000000, 0x800, "palettes standard : BG A, OBJ A, BG B, OBJ B (0x200 chacune)")
  add("oam.bin", 0x07000000, 0x800, "OAM : A 0x000-0x3FF, B 0x400-0x7FF")
  local ext = {}
  for _, z in ipairs(ZONES) do
    local top = 0
    for _, b in ipairs(BANKS) do
      local r, a = role(b, u8(b.r))
      if r == z.role and a then top = math.max(top, a + b.size - z.base) end
    end
    add(z.file, z.base, top, z.role .. " (étendue affectée)")
  end
  return out
end

local function bank_lines(lines)
  local cnts = {}
  for _, b in ipairs(BANKS) do
    local cnt = u8(b.r)
    cnts[#cnts + 1] = b.n .. "=" .. hex(cnt, 2)
    local r, a = role(b, cnt)
    lines[#lines + 1] = table.concat({ "V", b.n, hex(cnt, 2), r, a and hex(a, 8) or "-", hex(b.size) }, ";")
  end
  lines[#lines + 1] = "G;VRAMCNT;" .. table.concat(cnts, ";")
end

-- Palettes étendues : chaque banque affectée en « palette étendue », lue en mode LCDC.
local function ext_palettes(dir, lines)
  for _, b in ipairs(BANKS) do
    local cnt = u8(b.r)
    local r = role(b, cnt)
    if r:find("palette étendue", 1, true) then
      self_writing = true
      memory.write_u8(b.r, cnt & 0xF8, BUS)
      local back = u8(b.r)
      local data = block(b.lcdc, b.size)
      memory.write_u8(b.r, cnt, BUS)
      local restored = u8(b.r)
      self_writing = false
      local name = "extpal_" .. b.n .. ".bin"
      save(dir .. name, data)
      lines[#lines + 1] = table.concat({ "F", name, hex(b.lcdc, 8), hex(b.size), r ..
        " (banque " .. b.n .. " passée en LCDC : VRAMCNT lu " .. hex(back, 2) .. ", rétabli " ..
        hex(restored, 2) .. ")" }, ";")
    end
  end
end

local pending = {}   -- [N + 1] = { scène, dossier, mémoires, registres }
local last_scene = nil
local at_sets = {}
for scene, list in pairs(AT) do
  at_sets[scene] = {}
  for _, n in ipairs(list) do at_sets[scene][n] = true end
end

local function flush_counts(scene)
  local keys = {}
  for a, _ in pairs(film_counts) do keys[#keys + 1] = a end
  table.sort(keys)
  for _, a in ipairs(keys) do
    local c = film_counts[a]
    gw("C", scene, hex(a, 8), c[1], c[2], c[3])
  end
  film_counts = {}
end

local function snapshot_regs()
  local r = {}
  for _, e in ipairs(ENGINES) do
    local lines = {}
    engine_regs(e, lines)
    for _, l in ipairs(lines) do
      local f = {}
      for x in l:gmatch("[^;]+") do f[#f + 1] = x end
      r[e.name .. ";" .. f[3] .. ";" .. f[4]] = f[5]
    end
  end
  return r
end

event.onframeend(function()
  local n = emu.framecount()
  if PROBE2D_WINDOWS then
    local want = false
    for _, win in ipairs(PROBE2D_WINDOWS) do want = want or (win[1] <= n and n < win[2]) end
    watch(want)
  end
  if last_scene and FILM_SCENE ~= last_scene then flush_counts(last_scene) end
  last_scene = FILM_SCENE
  -- Fin de N + 1 : capture et comparaison.
  local p = pending[n]
  if p then
    pending[n] = nil
    client.screenshot(p.dir .. "shot.png")
    local lines = {}
    for _, m in ipairs(p.mems) do
      local now = block(m.addr, m.len)
      if now ~= m.data then
        local diff, first = 0, nil
        for i = 1, #now do
          if now:byte(i) ~= m.data:byte(i) then
            diff = diff + 1
            if first == nil then first = i - 1 end
          end
        end
        lines[#lines + 1] = table.concat({ "Δ", m.file, diff, hex(first) }, ";")
        save(p.dir .. m.file:gsub("%.bin$", "_next.bin"), now)
      end
    end
    local regs = snapshot_regs()
    local keys = {}
    for k, _ in pairs(regs) do keys[#keys + 1] = k end
    table.sort(keys)
    for _, k in ipairs(keys) do
      if regs[k] ~= p.regs[k] then lines[#lines + 1] = "r;" .. k .. ";" .. p.regs[k] .. ";" .. regs[k] end
    end
    local f = io.open(p.dir .. "next.txt", "w")
    if f then f:write(table.concat(lines, "\n"), (#lines > 0) and "\n" or ""); f:close() end
  end
  -- Fin de N : le relevé.
  if FILM_SCENE and at_sets[FILM_SCENE] and at_sets[FILM_SCENE][n] then
    local dir = DIR .. FILM_SCENE .. "_" .. n .. "/"
    gw("#", "relevé", FILM_SCENE, n)
    local lines = { table.concat({ "#", "probe2d", FILM_SCENE, n, n + 1, vcount() }, ";") }
    lines[#lines + 1] = "G;POWCNT1;" .. hex(u16(0x04000304), 4)
    bank_lines(lines)
    for k = 0, 3 do
      local b = 0x040000B0 + 12 * k
      lines[#lines + 1] = table.concat({ "D", k, hex(u32(b), 8), hex(u32(b + 4), 8), hex(u32(b + 8), 8) }, ";")
    end
    local ra = engine_regs(ENGINES[1], lines)
    local rb = engine_regs(ENGINES[2], lines)
    save(dir .. "regs_A.bin", ra)
    save(dir .. "regs_B.bin", rb)
    local mems = memories(lines)
    for _, m in ipairs(mems) do save(dir .. m.file, m.data) end
    ext_palettes(dir, lines)
    local f = io.open(dir .. "etat.txt", "w")
    if f then f:write(table.concat(lines, "\n"), "\n"); f:close()
    else gw("#", "erreur", "dossier absent", dir) end
    pending[n + 1] = { dir = dir, mems = mems, regs = snapshot_regs() }
  end
end, "Probe2dFrame")

-- client.exit() de pickup_film.lua suit la fin de la dernière scène sans nouvelle image : le
-- bilan C de cette scène et la durée sont écrits juste avant (client.exit enveloppé).
local exit = client.exit
local okexit = pcall(function()
  client.exit = function()
    if last_scene then flush_counts(last_scene) end
    gw("#", "durée (horloge du processus)", string.format("%.1f", os.clock() - t_start))
    glog:close()
    exit()
  end
end)
if not okexit then gw("#", "client.exit non enveloppé") end
if PROBE2D_LIBRARY then return end
-- Le film : celui de raster_probe.lua, dans l'arène de test puis dans deux autres arènes.
SWEEP_ONLY = { "leg;leg001" }
SWEEP_LIST = "C:/hadron/traces/shots/sheets.txt"
SWEEP_OUT = "probe2d/"
ARENAS = PROBE2D_ARENAS or { false, "stage030", "stage009" }
dofile("C:/hadron/tools/bizhawk-lua/sweep_film.lua")
