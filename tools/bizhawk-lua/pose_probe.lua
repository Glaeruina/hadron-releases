-- Phase 7, sous-étape 2, palier 2 (EXP-019, relevé 10) : le calcul de la pose de notre Robo,
-- os par os, à chaque pas. ROM USA.
--
-- Image : on filme chaque étape du calcul qui mène au bout du canon.
--   - entrée de 0x020F4CC0 (calcul de la pose, r0 = S) : position de départ (r1) ;
--   - chaque « dessin » de l'objet de rendu du corps (0x020A5E1C, r0 = S + 0x268) : n° de
--     passage et 24 mots de l'objet (animation, image… à identifier) ;
--   - rappels d'os : 0x020F4E58 (passage 1) et 0x020FA320 (passage 2, avant l'envoi de l'os) :
--     n° de l'os (rs + 0xAE), drapeaux de rs (+0x08) et le résultat d'animation de l'os
--     ([rs + 0xB4], 22 mots : drapeau, échelle, 2 × échelle « Ex », rotation 3 × 3, translation) ;
--   - la base : échelle (0x020A354C, r0), rotation (S + 0x104, 9 mots), translation (0x020A3574,
--     r0) ;
--   - les matrices relues : 0x020E979C (case 0x19, le canon) et 0x020FA820 / 0x020FA89C (après
--     les pièces du coude gauche et du dos).
-- Parcours : repos, marche, tir, saut.
--
-- Sortie : traces/pose_probe.log
--   P;image;position de départ (3)
--   R;image;passage;24 mots de S + 0x268
--   A;image;passage;rang;objet;image, poids, ressource, fonction, suivant;8 mots de la ressource
--   J;image;passage;os;drapeaux rs;22 mots
--   L;image;quoi (échelle | rotation | translation);mots
--   M;image;où (canon | gauche | dos);12 mots
--   K;image;touches ; #;repère;image
-- Avec GX_TRACE (gx_probe.lua, relevé 11), en plus, pendant le calcul de pose de notre Robo :
--   G;image;registre (décalage depuis 0x04000400);valeur;instruction (r15 − 8)
--      écriture dans un registre de matrices de la puce géométrique (0x04000400 à 0x04000470)
--   B;image;commande;nombre;paramètres          commande mise au tampon (0x020A6344)
--   F;image                                     vidage du tampon (0x020A6518)
-- gx_probe.lua remplace OUT, SEQUENCE et pose GX_TRACE (globales posées avant dofile).
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --fullscreen --lua=...\pose_probe.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = OUT_OVERRIDE or "C:/hadron/traces/pose_probe.log"
local BUS = "ARM9 System Bus"
local S = 0x021C0248
local ROB = S + 0x268

local SEQUENCE = SEQUENCE_OVERRIDE or {
  { "repos", {}, 20 },
  { "marche", { Down = true }, 30 }, { "repos", {}, 10 },
  { "B", { B = true }, 2 }, { "tir", {}, 60 },
  { "saut", { A = true }, 2 }, { "air", {}, 40 }, { "repos", {}, 30 },
}

local log = assert(io.open(OUT, "w"))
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

local armed = false
local inside = false -- dans le calcul de pose de notre Robo
local pass = 0

event.on_bus_exec(function()
  if not armed then return end
  inside = reg(0) == S
  if not inside then return end
  pass = 0
  log:write("P;", emu.framecount(), ";", words(reg(1), 3), "\n")
end, 0x020F4CC0, "PoseIn")

event.on_bus_exec(function()
  if not inside or reg(0) ~= ROB then return end
  pass = pass + 1
  log:write("R;", emu.framecount(), ";", pass, ";", words(ROB, 24), "\n")
  -- La chaîne des objets d'animation des os ([S + 0x268 + 0x10], suivant en + 0x10) :
  -- image, poids, ressource, fonction, suivant, puis 8 mots de la ressource.
  local obj, n = u32(ROB + 0x10), 0
  while obj ~= 0 and n < 4 do
    log:write("A;", emu.framecount(), ";", pass, ";", n, ";", string.format("%08X", obj), ";",
      words(obj, 5), ";", words(u32(obj + 8), 8), "\n")
    obj, n = u32(obj + 0x10), n + 1
  end
end, 0x020A5E1C, "Draw")

local function joint(tag)
  return function()
    if not inside then return end
    local rs = reg(0)
    if u32(u32(rs + 4) + 0x2C) ~= S then return end
    log:write("J;", emu.framecount(), ";", tag, ";", memory.read_u8(rs + 0xAE, BUS), ";",
      string.format("%X", u32(rs + 8)), ";", words(u32(rs + 0xB4), 22), "\n")
  end
end
event.on_bus_exec(joint(1), 0x020F4E58, "Joint1")
event.on_bus_exec(joint(2), 0x020FA320, "Joint2")

event.on_bus_exec(function()
  if not inside then return end
  log:write("L;", emu.framecount(), ";echelle;", words(reg(0), 3), "\n")
  log:write("L;", emu.framecount(), ";rotation;", words(S + 0x104, 9), "\n")
end, 0x020A354C, "BaseScale")
event.on_bus_exec(function()
  if not inside then return end
  log:write("L;", emu.framecount(), ";translation;", words(reg(0), 3), "\n")
end, 0x020A3574, "BaseTrans")

local function matrix(tag)
  return function()
    if not armed or reg(tag == "canon" and 5 or 4) ~= S then return end
    local base = reg(13) + (tag == "canon" and 0x4C or 0xC)
    log:write("M;", emu.framecount(), ";", tag, ";", words(base, 12), "\n")
  end
end
event.on_bus_exec(matrix("canon"), 0x020E979C, "MatGun")
event.on_bus_exec(matrix("gauche"), 0x020FA820, "MatLeft")
event.on_bus_exec(matrix("dos"), 0x020FA89C, "MatBack")

-- Relevé 11 : ce que la NitroSystem envoie à la puce géométrique pendant notre calcul de pose.
if GX_TRACE then
  -- Fin du calcul de pose (0x020F4E44 : retour de 0x020F4CC0, pièces comprises) : on cesse
  -- d'écouter, sinon le dessin de toute l'image suivrait.
  event.on_bus_exec(function() inside = false end, 0x020F4E44, "PoseOut")
  -- 0x04000400 (file de commandes) et les registres de matrices 0x04000440 à 0x04000470 :
  -- 14 guets d'écriture.
  for offset = 0x40, 0x70, 4 do
    event.on_bus_write(function(_, value)
      if not inside then return end
      log:write("G;", emu.framecount(), ";", string.format("%02X", offset), ";",
        value and s32(value) or "?", ";", string.format("%08X", (reg(15) - 8) & 0xFFFFFFFF), "\n")
    end, 0x04000400 + offset, "Gx" .. offset)
  end
  event.on_bus_write(function(_, value)
    if not inside then return end
    log:write("G;", emu.framecount(), ";00;", value and s32(value) or "?", ";",
      string.format("%08X", (reg(15) - 8) & 0xFFFFFFFF), "\n")
  end, 0x04000400, "GxFifo")
  event.on_bus_exec(function()
    if not inside then return end
    local n = reg(2)
    log:write("B;", emu.framecount(), ";", string.format("%02X", reg(0)), ";", n, ";",
      n > 0 and words(reg(1), math.min(n, 16)) or "", "\n")
  end, 0x020A6344, "GeBuffer")
  event.on_bus_exec(function()
    if not inside then return end
    log:write("F;", emu.framecount(), "\n")
  end, 0x020A6518, "GeFlush")
end

-- Manette (comme les films).
local dest = nil
event.on_bus_exec(function() dest = reg(1) end, 0x02027F30, "PadIn")
event.on_bus_exec(function()
  if dest == nil then return end
  if armed then
    log:write("K;", emu.framecount(), ";", memory.read_u16_le(dest + 4, BUS), "\n")
  end
  dest = nil
end, 0x02028068, "PadOut")

-- Attente du combat : la caméra passe en mode 1 puis en mode 4 (comme les films).
local mode, seen_one = nil, false
event.on_bus_exec(function()
  mode = reg(1)
  if mode == 1 then seen_one = true end
end, 0x020E8E64, "Modes")

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
joypad.set({ R = true })
emu.frameadvance()
joypad.set({ R = true })
emu.frameadvance()
local waited = 0
while not (seen_one and mode == 4) and waited < 900 do
  emu.frameadvance()
  waited = waited + 1
end
for _ = 1, 30 do emu.frameadvance() end
armed = true
log:write("#;début;", emu.framecount(), "\n")
for _, move in ipairs(SEQUENCE) do
  log:write("#;", move[1], ";", emu.framecount(), "\n")
  for _ = 1, move[3] do
    joypad.set(move[2])
    emu.frameadvance()
  end
end
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
