-- Phase 9, sous-étape 1 (3D de base façon DS), palier 1 : où et comment CRA règle les
-- lumières et les couleurs des matériaux pendant un combat. ROM USA. Lancé par l'assistant.
--
-- Image : la puce 3D de la DS éclaire chaque sommet avec 4 lampes (direction + couleur) et
-- la « peinture » du matériau (diffuse, ambiante, spéculaire, émission). On écoute qui règle
-- les lampes, quelles valeurs partent vers la puce, à quel moment de l'image, et qui repeint
-- les matériaux des Robos pendant le jeu.
--
-- Adresses lues dans le code (désassemblage, voir le rapport du palier) :
--   0x020A3518  réglage d'une lampe : direction (r0 = n°, r1..r3 = x, y, z en 4.12),
--               rangée tassée en 1.0.9 dans le bloc global de la NitroSystem (0x020DE2DC + 4 n)
--   0x020A3504  réglage d'une lampe : couleur (r0 = n°, r1 = BGR555), rangée en 0x020DE304 + 4 n
--   0x020245E8  les 4 lampes lues dans un bloc (r0 + 0x184, 4 × 24 octets : x, y, z, r, g, b)
--   0x020E8F14  une lampe dirigée selon un vecteur calculé dans la boucle du combat
--   0x020F1240, 0x0204D12C, 0x02099458  réglages fixes (lampe 0 seule, blanche)
--   0x020A6F70 / 6FB0 / 6FF0 / 7030  pour tous les matériaux d'un modèle : lampes allumées
--               (bits 0-3 de POLYGON_ATTR), spéculaire, ambiante, diffuse
--   0x020A72D0 / 7314 / 7358 / 739C / 73E0  même chose pour un seul matériau
--   0x020A6344  tampon de commandes de la NitroSystem (r0 = commande ou mot tassé, r1 = paramètres,
--               r2 = nombre) ; 0x02072930 / 0x02072B2C : envoi d'une liste par DMA (r1, r2 octets)
--   0x040004C0..0x040004D0  registres DIF_AMB, SPE_EMI, LIGHT_VECTOR, LIGHT_COLOR, SHININESS
--
-- Scènes :
--   garage   combat-depart.State, R : arène de test (stage018) ; repos, marche, tour de caméra
--   fusion   suite du garage : jauge forcée, écran touché (Fusion pure), jusqu'à la fin
--   vrai     vrai-combat-depart.State, Start : vrai combat (stage001), canon, cube, sortie
--   deploye  vrai-combat-deploye.State : vrai combat déjà commencé, repos puis marche
--
-- Sortie : traces/light_probe.log (une ligne par événement ; champs séparés par « ; »)
--   #;scène;image;repère
--   V;scène;image;n°;x;y;z;mot tassé;appelant     réglage d'une direction de lampe
--   C;scène;image;n°;couleur;r;g;b;appelant       réglage d'une couleur de lampe
--   T;scène;image;bloc;appelant;24 mots de bloc + 0x184   les 4 lampes lues dans un bloc
--   Y;scène;image;n°;x;y;z;appelant               lampe dirigée par 0x020E8F14 (vecteur reçu)
--   Z;scène;image;S;place (3);point;point (3);cam+décalage   les deux termes de ce vecteur
--   I;scène;image;fonction;appelant               réglage fixe
--   M;scène;image;réglage;modèle;a1;a2;appelant   repeinte d'un matériau (à chaque changement)
--   G;scène;image;20 mots de 0x020DE2D0           bloc global (lampes) à chaque changement
--   X;scène;image;source;rang;commande;valeur;lecture;adresse;contexte
--                                                 commande d'éclairage partie vers la puce
--                                                 (source O = tampon, D = DMA, F = file écrite)
--   R;scène;image;registre;valeur;instruction     écriture directe dans un registre 0x040004C0..D0
--   D;scène;image;rang;fonction;r0;appelant       entrée d'une fonction de dessin (images pleines)
--   N;scène;image;tampon;dma;file                 nombre d'appels (images pleines)
--   S;scène;image;qui;S                           adresses des Robos
--   P;scène;image;qui;pièce;modèle;n;(diffAmb;specEmi;polyAttr) × n   matériaux en mémoire
--   Q;scène;image;qui;pièce;couleur de S;couleur de la fiche;niveau
--   U;scène;image;qui;retour de 0x02101920        état de la Fusion
-- Captures : traces/light_probe_<scène>_<n>.png

local OUT = "C:/hadron/traces/light_probe.log"
local SHOTS = "C:/hadron/traces/light_probe_"
local STATE_DIR = "C:/Emulators/BizHawk/NDS/State/"
local BUS = "ARM9 System Bus"
local GLB = 0x020DE2D0

local log = assert(io.open(OUT, "w"))
local scene = "?"
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function u16(a) return memory.read_u16_le(a, BUS) end
local function u8(a) return memory.read_u8(a, BUS) end
local function write(tag, ...)
  log:write(table.concat({ tag, scene, emu.framecount(), ... }, ";"), "\n")
end
local function mark(name) write("#", name) end

-- Lectures des mots de la puce.
local function s10(v)
  v = v & 0x3FF
  if v >= 0x200 then return v - 0x400 end
  return v
end
local function rgb(c) return (c & 31) .. "," .. ((c >> 5) & 31) .. "," .. ((c >> 10) & 31) end
local function decode(cmd, v)
  if cmd == 0x32 then
    return "L" .. (v >> 30) .. " " .. s10(v) .. "," .. s10(v >> 10) .. "," .. s10(v >> 20)
  elseif cmd == 0x33 then
    return "L" .. (v >> 30) .. " " .. rgb(v)
  elseif cmd == 0x30 then
    return "dif " .. rgb(v) .. (((v >> 15) & 1) == 1 and " sommet" or "") .. " amb " .. rgb(v >> 16)
  elseif cmd == 0x31 then
    return "spe " .. rgb(v) .. (((v >> 15) & 1) == 1 and " table" or "") .. " emi " .. rgb(v >> 16)
  elseif cmd == 0x29 then
    return "lampes " .. (v & 15) .. " mode " .. ((v >> 4) & 3) .. " alpha " .. ((v >> 16) & 31)
      .. " id " .. ((v >> 24) & 63)
  end
  return ""
end

-- Nombre de paramètres de chaque commande (GBATEK, « DS 3D Geometry Commands »).
local PARAMS = {
  [0x10] = 1, [0x11] = 0, [0x12] = 1, [0x13] = 1, [0x14] = 1, [0x15] = 0, [0x16] = 16,
  [0x17] = 12, [0x18] = 16, [0x19] = 12, [0x1A] = 9, [0x1B] = 3, [0x1C] = 3,
  [0x20] = 1, [0x21] = 1, [0x22] = 1, [0x23] = 2, [0x24] = 1, [0x25] = 1, [0x26] = 1,
  [0x27] = 1, [0x28] = 1, [0x29] = 1, [0x2A] = 1, [0x2B] = 1,
  [0x30] = 1, [0x31] = 1, [0x32] = 1, [0x33] = 1, [0x34] = 32,
  [0x40] = 1, [0x41] = 0, [0x50] = 1, [0x60] = 1, [0x70] = 3, [0x71] = 2, [0x72] = 1,
}
local WATCHED = { [0x29] = true, [0x30] = true, [0x31] = true, [0x32] = true, [0x33] = true,
  [0x34] = true }
local MATRIX = { [0x10] = "MODE", [0x11] = "PUSH", [0x12] = "POP", [0x13] = "STORE",
  [0x14] = "RESTORE", [0x15] = "IDENTITY", [0x16] = "LOAD44", [0x17] = "LOAD43",
  [0x18] = "MULT44", [0x19] = "MULT43", [0x1A] = "MULT33", [0x1B] = "SCALE", [0x1C] = "TRANS" }

-- Images pleines : tout est noté (commandes, dessins) ; sinon seulement les réglages.
local full = false
local seq = 0
local context = ""          -- dernières commandes de matrice vues avant une commande d'éclairage
local last_draw = "-"
local counts = { op = 0, dma = 0, fifo = 0 }

local function push_context(cmd, first)
  local name = MATRIX[cmd]
  if not name then return end
  if cmd == 0x10 or cmd == 0x12 or cmd == 0x13 or cmd == 0x14 then
    name = name .. "(" .. tostring(first) .. ")"
  end
  context = context .. " " .. name
  if #context > 80 then context = string.sub(context, -80) end
end

-- Parcourt une liste tassée : get(i) rend le i-ᵉ mot (0 = premier), n = nombre de mots.
-- first_cmd : mot de commande déjà connu (tampon : r0), alors get(0) est le 1ᵉʳ paramètre.
local function parse(src, get, n, where, first_cmd)
  local i = 0
  while i < n or first_cmd do
    local w
    if first_cmd then w = first_cmd; first_cmd = nil else w = get(i); i = i + 1 end
    for k = 0, 3 do
      local cmd = (w >> (8 * k)) & 0xFF
      if k > 0 and cmd == 0 then break end
      local np = PARAMS[cmd] or 0
      if WATCHED[cmd] then
        seq = seq + 1
        if cmd == 0x34 then
          local t = {}
          for j = 0, 31 do t[#t + 1] = string.format("%08X", get(i + j) & 0xFFFFFFFF) end
          write("X", src, seq, "34", table.concat(t, ""), "SHININESS", where, context)
        else
          local v = get(i) & 0xFFFFFFFF
          write("X", src, seq, string.format("%02X", cmd), hex(v), decode(cmd, v), where,
            last_draw .. " |" .. context)
        end
      elseif np > 0 or MATRIX[cmd] then
        push_context(cmd, np > 0 and get(i) or "")
      end
      i = i + np
    end
  end
end

-- 1. Les réglages de la NitroSystem (toujours notés).
event.on_bus_exec(function()
  local id = reg(0)
  local x, y, z = reg(1), reg(2), reg(3)
  local packed = (((x >> 3) & 0x3FF) | (((y >> 3) & 0x3FF) << 10) | (((z >> 3) & 0x3FF) << 20)
    | (id << 30)) & 0xFFFFFFFF
  local function sx(v) v = v & 0xFFFF; if v >= 0x8000 then v = v - 0x10000 end; return v end
  write("V", id, sx(x), sx(y), sx(z), hex(packed), hex(reg(14)))
end, 0x020A3518, "LightVec")
event.on_bus_exec(function()
  local c = reg(1) & 0xFFFF
  write("C", reg(0), string.format("%04X", c), c & 31, (c >> 5) & 31, (c >> 10) & 31,
    hex(reg(14)))
end, 0x020A3504, "LightCol")
event.on_bus_exec(function()
  local b = reg(0)
  local t = {}
  for k = 0, 23 do t[#t + 1] = s32(b + 0x184 + 4 * k) end
  write("T", hex(b), hex(reg(14)), table.concat(t, ";"))
end, 0x020245E8, "StageLights")
event.on_bus_exec(function()
  local v = reg(1)
  write("Y", reg(0), s32(v), s32(v + 4), s32(v + 8), hex(reg(14)))
end, 0x020E8F14, "LightFrom")
-- D'où vient le vecteur de la lampe 2 : 0x020E68A8 calcule (r0) − (r1) juste avant 0x020E8F14.
-- r0 = place d'un Robo (S + 0x70), r1 = un point ; r7 = le monde (caméras en r7 + 0x9258).
event.on_bus_exec(function()
  local a, b, w = reg(0), reg(1), reg(7)
  write("Z", hex(a - 0x70), s32(a), s32(a + 4), s32(a + 8), hex(b), s32(b), s32(b + 4),
    s32(b + 8), "cam+" .. string.format("%X", b - (w + 0x9258)))
end, 0x020E68A8, "LightSub")
for _, f in ipairs({ 0x020F1240, 0x0204D12C, 0x02099458, 0x0206C4E4 }) do
  event.on_bus_exec(function() write("I", hex(f), hex(reg(14))) end, f, "Fixed" .. f)
end

-- 2. Les repeintes des matériaux (notées quand elles changent, ou toutes en image pleine).
local SETTERS = {
  [0x020A6F70] = "tous.lampes", [0x020A6FB0] = "tous.spe", [0x020A6FF0] = "tous.amb",
  [0x020A7030] = "tous.dif", [0x020A72D0] = "un.lampes", [0x020A7314] = "un.emi",
  [0x020A7358] = "un.spe", [0x020A739C] = "un.amb", [0x020A73E0] = "un.dif",
}
local last_set = {}
for addr, name in pairs(SETTERS) do
  event.on_bus_exec(function()
    local mdl, a1, a2 = reg(0), reg(1), reg(2)
    local one = string.sub(name, 1, 2) == "un"
    local key = name .. hex(mdl) .. (one and hex(a1) or "")
    local val = one and hex(a2) or hex(a1)
    if full or last_set[key] ~= val then
      last_set[key] = val
      local lr = reg(14)
      if string.sub(name, 1, 4) == "tous" then
        write("M", name, hex(mdl), string.format("%04X", a1 & 0xFFFF), "-", hex(lr))
      else
        write("M", name, hex(mdl), a1, string.format("%04X", a2 & 0xFFFF), hex(lr))
      end
    end
  end, addr, "Set" .. name)
end

-- 3. Écritures directes dans les registres d'éclairage.
-- (Le guet peut être appelé pour une autre adresse que la sienne : on garde seulement la bonne,
-- et on compte les autres.)
local stray = 0
for _, off in ipairs({ 0xC0, 0xC4, 0xC8, 0xCC, 0xD0 }) do
  event.on_bus_write(function(addr, value)
    if addr ~= 0x04000400 + off then stray = stray + 1; return end
    write("R", string.format("%03X", 0x400 + off), value and hex(value) or "?", hex(reg(15) - 8))
  end, 0x04000400 + off, "Port" .. off)
end

-- 4. Tampon de commandes et DMA (images pleines seulement : on cherche les commandes d'éclairage).
local function on_op()
  if not full then return end
  counts.op = counts.op + 1
  local op, p, n = reg(0), reg(1), reg(2)
  parse("O", function(i) return u32(p + 4 * i) end, n, hex(reg(14)), op)
end
local function on_dma()
  if not full then return end
  counts.dma = counts.dma + 1
  local src, bytes = reg(1), reg(2)
  local nw = bytes // 4
  if nw <= 0 or nw > 65536 then return end
  local b = memory.read_bytes_as_array(src, nw * 4, BUS)
  local function get(i)
    local o = 4 * i + 1
    if o + 3 > #b then return 0 end
    return b[o] | (b[o + 1] << 8) | (b[o + 2] << 16) | (b[o + 3] << 24)
  end
  parse("D", get, nw, hex(reg(14)) .. "@" .. hex(src))
end
event.on_bus_exec(on_op, 0x020A6344, "GeBuffer")
event.on_bus_exec(on_dma, 0x02072930, "GeDmaAsync")
event.on_bus_exec(on_dma, 0x02072B2C, "GeDma")

-- 5. File de commandes écrite par le processeur (posée seulement pendant les images pleines).
local fifo_words, fifo_need, fifo_cmds = {}, 0, {}
local function fifo_write(_, value)
  counts.fifo = counts.fifo + 1
  if value == nil then return end
  local pc = hex(reg(15) - 8)
  if fifo_need == 0 then
    -- un mot de commande : on prépare la file des commandes attendues et de leurs paramètres
    fifo_cmds = {}
    for k = 0, 3 do
      local cmd = (value >> (8 * k)) & 0xFF
      if k > 0 and cmd == 0 then break end
      fifo_cmds[#fifo_cmds + 1] = { cmd = cmd, np = PARAMS[cmd] or 0, got = {} }
      fifo_need = fifo_need + (PARAMS[cmd] or 0)
    end
    -- commandes sans paramètre : contexte seulement
    for _, c in ipairs(fifo_cmds) do if c.np == 0 then push_context(c.cmd, "") end end
    return
  end
  fifo_need = fifo_need - 1
  for _, c in ipairs(fifo_cmds) do
    if #c.got < c.np then
      c.got[#c.got + 1] = value
      if #c.got == c.np then
        if WATCHED[c.cmd] then
          seq = seq + 1
          if c.cmd == 0x34 then
            local t = {}
            for _, w in ipairs(c.got) do t[#t + 1] = string.format("%08X", w & 0xFFFFFFFF) end
            write("X", "F", seq, "34", table.concat(t, ""), "SHININESS", pc, context)
          else
            local v = c.got[1] & 0xFFFFFFFF
            write("X", "F", seq, string.format("%02X", c.cmd), hex(v), decode(c.cmd, v), pc,
              last_draw .. " |" .. context)
          end
        else
          push_context(c.cmd, c.got[1])
        end
      end
      break
    end
  end
end

-- 6. Repères de dessin (images pleines) : entrées des fonctions qui dessinent ou préparent.
local DRAWS = { 0x020E9B48, 0x020F4668, 0x020F4BAC, 0x02024D94, 0x02025DF4, 0x02026FF0,
  0x02032CF4, 0x02032DD4, 0x02033014, 0x02054D04, 0x020EA1C4, 0x020EAECC, 0x020EC7D4,
  0x020EE4C4, 0x020EF050, 0x020F0224, 0x020F06C8, 0x020F07DC, 0x020F1E5C, 0x020F4CC0,
  0x020FB634, 0x020FBD60, 0x020A3F74 }
for _, f in ipairs(DRAWS) do
  event.on_bus_exec(function()
    if not full then return end
    seq = seq + 1
    last_draw = hex(f)
    write("D", seq, hex(f), hex(reg(0)), hex(reg(14)))
  end, f, "Draw" .. f)
end

-- 7. Les Robos (adresses vues à l'entrée d'UpdateRobo) et l'état de la Fusion.
local robos = {}
local function who(s)
  for i, r in ipairs(robos) do if r == s then return i end end
  return hex(s)
end
event.on_bus_exec(function()
  local s = reg(0)
  for _, r in ipairs(robos) do if r == s then return end end
  if #robos < 2 then
    robos[#robos + 1] = s
    write("S", #robos, hex(s))
  end
end, 0x020F5050, "RoboIn")
local soul_state = {}
event.on_bus_exec(function()
  local s, r = reg(9), reg(0)
  if soul_state[s] ~= r then
    soul_state[s] = r
    write("U", who(s), r)
  end
end, 0x020F9974, "SoulUpd")

-- Modes du combat (comme soul_probe.lua) : on attend le mode 4 (combat) avant de jouer.
local mode, seen_one = nil, false
event.on_bus_exec(function()
  mode = reg(1)
  if mode == 1 then seen_one = true end
end, 0x020E8E64, "Modes")
local pad_reads = 0
event.on_bus_exec(function() pad_reads = pad_reads + 1 end, 0x02027F30, "PadIn")

-- Matériaux d'un modèle NitroSystem en mémoire (même chemin que les réglages 0x020A71C0…).
local PARTS = { { "corps", 0x264 }, { "pistolet", 0xD98 }, { "bombe", 0x3310 },
  { "pod", 0x34C4 }, { "jambes", 0x399C } }
local function materials(mdl)
  if mdl < 0x02000000 or mdl >= 0x02400000 then return 0, "" end
  local lr = mdl + u32(mdl + 8)
  local n = u8(mdl + 0x18)
  if n > 64 then return n, "?" end
  local dict = lr + 4
  local off = u16(lr + 0xA)
  local stride = u16(dict + off)
  local t = {}
  for m = 0, n - 1 do
    local entry = dict + off + stride * m
    local mat = lr + u32(entry + 4)
    t[#t + 1] = hex(u32(mat + 4)) .. ";" .. hex(u32(mat + 8)) .. ";" .. hex(u32(mat + 0xC))
  end
  return n, table.concat(t, ";")
end
-- Couleurs de départ gardées dans S, couleurs des fiches, niveaux (lus par 0x020F4668).
local COLORS = {
  { "corps", 0xB, 0x370, 0x24C, 0x4, 0x17 }, { "pistolet", 0xD08, 0x2E24, 0xA8, 0x8, 0x3 },
  { "bombe", 0x2E2C, 0x3424, 0x94, 0xC, 0x3 }, { "pod", 0x3429, 0x346C, 0xFC, 0x10, 0x3 },
  { "jambes", 0x38A8, 0x39CC, 0xC4, 0x14, 0x6 },
}
local function dump_robos()
  for i, s in ipairs(robos) do
    for _, p in ipairs(PARTS) do
      local mdl = u32(s + p[2])
      local n, mats = materials(mdl)
      write("P", i, p[1], hex(mdl), n, mats)
    end
    for _, c in ipairs(COLORS) do
      local own = u8(s + c[2]) .. "," .. u8(s + c[2] + 1) .. "," .. u8(s + c[2] + 2)
      local fiche = u32(s + c[3])
      local fc = "?"
      if fiche >= 0x02000000 and fiche < 0x02400000 then
        fc = u8(fiche + c[4]) .. "," .. u8(fiche + c[4] + 1) .. "," .. u8(fiche + c[4] + 2)
      end
      local lv = "?"
      local p = u32(s + 0x32C + c[5])
      if p >= 0x02000000 and p < 0x02400000 then lv = memory.read_s8(p + c[6], BUS) end
      write("Q", i, c[1], own, fc, lv)
    end
    write("Q", i, "corps.S+2C0", string.format("%04X;%04X;%04X", u16(s + 0x2C0), u16(s + 0x2C2),
      u16(s + 0x2C4)), "amb;dif;spe")
  end
end

-- Bloc global (lampes) : noté à chaque changement, lu en fin d'image.
local last_glb = ""
local function check_glb()
  local t = {}
  for k = 0, 19 do t[#t + 1] = hex(u32(GLB + 4 * k)) end
  local s = table.concat(t, ";")
  if s ~= last_glb then
    last_glb = s
    write("G", s)
  end
end

local shots = 0
local function frame(keys, touch)
  if keys then joypad.set(keys) end
  if touch then
    joypad.set({ Touch = true })
    joypad.setanalog({ ["Touch X"] = 128, ["Touch Y"] = 96 })
  end
  emu.frameadvance()
  check_glb()
end
local function idle(n, keys)
  for _ = 1, n do frame(keys) end
end

-- Une image pleine (deux de suite) : tout est noté, plus une capture.
local function full_frames(name, n)
  mark("pleine " .. name)
  dump_robos()
  event.on_bus_write(fifo_write, 0x04000400, "GxFifo")
  for _ = 1, n or 2 do
    full = true
    seq, context, last_draw = 0, "", "-"
    counts = { op = 0, dma = 0, fifo = 0 }
    fifo_need, fifo_cmds = 0, {}
    mark("image")
    emu.frameadvance()
    full = false
    write("N", counts.op, counts.dma, counts.fifo)
    check_glb()
  end
  event.unregisterbyname("GxFifo")
  shots = shots + 1
  client.screenshot(SHOTS .. scene .. "_" .. shots .. ".png")
end

local function load(name)
  assert(savestate.load(STATE_DIR .. name, true), "sauvegarde d'état introuvable : " .. name)
  robos, soul_state, last_set, last_glb = {}, {}, {}, ""
  mode, seen_one, pad_reads = nil, false, 0
  mark("chargé " .. name)
  check_glb()
end

-- Scène garage (stage018) et Fusion pure.
scene = "garage"
load("combat-depart.State")
frame({ R = true }); frame({ R = true })
local waited = 0
while not (seen_one and mode == 4) and waited < 900 do frame(nil); waited = waited + 1 end
idle(30)
full_frames("repos")
mark("marche")
idle(60, { Left = true })
full_frames("après marche")
idle(60, { Up = true })
idle(30)
full_frames("après montée")

scene = "fusion"
local S = robos[1]
local function at(x, z) return { math.floor(x * 4096), 410, math.floor(z * 4096) } end
if S and robos[2] then
  for i, c in ipairs(at(-70, 15)) do memory.write_s32_le(S + 0x70 + 4 * (i - 1), c, BUS) end
  for i, c in ipairs(at(-30, 15)) do memory.write_s32_le(robos[2] + 0x70 + 4 * (i - 1), c, BUS) end
  idle(20)
  local max = s32(S + 0x2C8 + 0x14)
  if max <= 0 then max = 450 end
  memory.write_s32_le(S + 0x2C8 + 0x20, 1, BUS)
  memory.write_s32_le(S + 0x2C8 + 0xC, max, BUS)
  idle(10)
  mark("toucher")
  for _ = 1, 4 do frame(nil, true) end
  local caught4, caught5, left, n = false, false, false, 0
  while n < 2400 do
    frame(nil)
    n = n + 1
    local st = soul_state[S]
    if st == 4 and not caught4 then caught4 = true; idle(5); full_frames("fusion état 4") end
    if n == 120 then full_frames("fusion +120") end
    if st == 5 and not caught5 then caught5 = true; idle(5); full_frames("fusion état 5") end
    local g = s32(S + 0x2C8 + 8)
    if g ~= 0 then left = true elseif left then break end
  end
  mark("fin de la fusion")
  idle(60)
  full_frames("après la fusion")
else
  mark("Robos introuvables")
end

-- Scène vrai combat (stage001) : du menu au combat.
scene = "vrai"
load("vrai-combat-depart.State")
frame({ Start = true }); frame({ Start = true })
local n = 0
while pad_reads == 0 and n < 900 do frame(nil); n = n + 1 end
idle(60)
full_frames("canon")
n = 0
while not (mode == 4) and n < 2400 do
  frame((n % 4 < 2) and { A = true } or nil)
  n = n + 1
end
mark("mode 4")
idle(120)
full_frames("combat")

-- Scène vrai combat déjà déployé.
scene = "deploye"
load("vrai-combat-deploye.State")
idle(30)
full_frames("repos")
idle(60, { Right = true })
full_frames("après marche")

mark("fin ; appels du guet des registres pour d'autres adresses : " .. stray)
log:close()
client.exit()
