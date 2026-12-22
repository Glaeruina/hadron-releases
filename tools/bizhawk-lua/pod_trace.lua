-- Phase 8, sous-étape 2 (EXP-030, relevés 2 et 3) : l'objet pod pas à pas. Sans personne
-- devant. ROM USA. Lancé par l'assistant. Calqué sur bomb_trace.lua (EXP-028).
--
-- L'objet pod est en S + 0x3428 (relevé 1) ; on le vide jusqu'à S + 0x39F0 (début des
-- réglages du Robo), soit 370 mots. UpdatePod (0x020F20A0, notre nom) reçoit r0 = l'objet,
-- r3 = la position de l'adversaire ; la sortie est guettée à l'adresse de retour (r14).
--
-- Des scènes (relevé 3), comme bomb_trace.lua : chacune repart de la sauvegarde, équipe son
-- pod (equip_pod.lua), pose les Robos (arène de test) et écrit son fichier. La scène
-- « releve2 » est le relevé 2 (traces/pod_trace.log) : L bref, 200 images ; deux L brefs à
-- 10 images d'écart, 200 images ; L tenu 30 images, 200 images.
--
-- Sortie : traces/pod_trace.log (releve2), traces/pod_<scène>.log (les autres)
--   #;scène;nom;pod
--   L;image;nom demandé (catégorie 10)
--   I;image;état du générateur;r1;r2;r3;position visée ([r3], 3);mots de l'objet (370)
--   C;image;notre centre (3);notre rayon;centre de l'adversaire (3);son rayon;notre attaque
--                                                              (juste après chaque ligne I)
--   O;image;état du générateur;mots de l'objet
--   A;image;direction reçue (3);en l'air;charge;appelant       entrée de LaunchPod
--   H;image;appelant;r0;[sp];fiche du coup (8 mots);genre;direction (3);[sp+4];[sp+8]  AddHit
--   Q;image;qui;rayon du Robo;centre (3);âge;rayon de la boule;centre (3);bits      (bombe)
--   S;image;S+4;S+0x48                                         notre Robo, quand ça change
--   #;repère;image
--
-- Variable facultative : POD_ONLY = { "mur", … } (sinon toutes les scènes).

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT_DIR = "C:/hadron/traces/"
local BUS = "ARM9 System Bus"
EQUIP_ONLY = true
dofile("C:/hadron/tools/bizhawk-lua/equip_pod.lua")
EQUIP_ONLY = nil
local S = 0x021C0248
local S2 = 0x021C3D14
local POD = S + 0x3428
local WORDS = (0x39F0 - 0x3428) // 4
local RAND = 0x020C85B0

local log = nil
local armed = false
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function i32(a) return memory.read_s32_le(a, BUS) end
local function at(x, z) return { math.floor(x * 4096), 410, math.floor(z * 4096) } end
local function object_words()
  local out = {}
  for k = 0, WORDS - 1 do out[#out + 1] = i32(POD + 4 * k) end
  return table.concat(out, ";")
end

-- Entrée d'UpdatePod ; la sortie est guettée à chaque adresse de retour rencontrée.
local inside = false
local exits = {}
local function on_exit()
  if not inside then return end
  inside = false
  log:write("O;", emu.framecount(), ";", hex(memory.read_u32_le(RAND, BUS)), ";",
    object_words(), "\n")
end
event.on_bus_exec(function()
  if not armed or reg(0) ~= POD then return end
  inside = true
  local r3 = reg(3)
  log:write(table.concat({ "I", emu.framecount(), hex(memory.read_u32_le(RAND, BUS)),
    hex(reg(1)), hex(reg(2)), hex(r3), i32(r3), i32(r3 + 4), i32(r3 + 8), object_words() }, ";"),
    "\n")
  -- Les deux Robos tels que le pod les voit (GetHitSphere) : centre [R + 4], rayon
  -- [[R + 0x6C] + 0x23C], avec R = [pod + 0x38] (nous) et [pod + 0x3C] (l'adversaire) ;
  -- notre attaque passée à l'explosion (s16 [R + 0x7A0]).
  local out = { "C", emu.framecount() }
  for _, field in ipairs({ 0x38, 0x3C }) do
    local robot = memory.read_u32_le(POD + field, BUS)
    for k = 0, 2 do out[#out + 1] = i32(robot + 4 + 4 * k) end
    out[#out + 1] = i32(memory.read_u32_le(robot + 0x6C, BUS) + 0x23C)
  end
  out[#out + 1] = memory.read_s16_le(memory.read_u32_le(POD + 0x38, BUS) + 0x7A0, BUS)
  log:write(table.concat(out, ";"), "\n")
  local back = reg(14) & 0xFFFFFFFE
  if not exits[back] then
    exits[back] = true
    event.on_bus_exec(on_exit, back, "PodOut" .. hex(back))
  end
end, 0x020F20A0, "PodIn")

-- LaunchPod (0x020F1950) : direction reçue ([r1], 3), en l'air (r2), charge ([r0 + 8]),
-- appelant.
event.on_bus_exec(function()
  if not armed or reg(0) ~= POD then return end
  local d = reg(1)
  log:write(table.concat({ "A", emu.framecount(), i32(d), i32(d + 4), i32(d + 8), reg(2),
    memory.read_u16_le(POD + 8, BUS), hex(reg(14)) }, ";"), "\n")
end, 0x020F1950, "PodLaunch")

-- Le test de touche d'une boule d'explosion (code de la bombe, EXP-028, relevé 5).
for who, addr in pairs({ [1] = 0x020EA504, [2] = 0x020EA620 }) do
  event.on_bus_exec(function()
    if not armed then return end
    local sp, e = reg(13), reg(5)
    log:write(table.concat({ "Q", emu.framecount(), who, i32(sp + 0x40), i32(sp + 0x44),
      i32(sp + 0x48), i32(sp + 0x4C), memory.read_u16_le(e + 4, BUS), i32(e + 8), i32(e + 0xC),
      i32(e + 0x10), i32(e + 0x14), memory.read_u16_le(e + 2, BUS) }, ";"), "\n")
  end, addr, "BlastTest" .. who)
end

event.on_bus_exec(function()
  if not armed then return end
  local out = { "H", emu.framecount(), hex(reg(14)), hex(reg(0)), memory.read_s32_le(reg(13), BUS) }
  for k = 0, 7 do out[#out + 1] = i32(reg(3) + 4 * k) end
  out[#out + 1] = reg(1) & 0xFFFF
  for k = 0, 2 do out[#out + 1] = i32(reg(2) + 4 * k) end
  out[#out + 1] = i32(reg(13) + 4)
  out[#out + 1] = i32(reg(13) + 8)
  log:write(table.concat(out, ";"), "\n")
end, 0x020F13A4, "AddHit")

-- L'IA de l'adversaire muette ; notre sous-état et notre état quand ils changent.
local last = nil
event.on_bus_exec(function()
  local s = reg(0)
  if s == S2 then
    memory.write_u16_le(S2 + 0x3ABC, 0, BUS)
    memory.write_u16_le(S2 + 0x3ABE, 0, BUS)
    memory.write_u16_le(S2 + 0x3AC0, 0, BUS)
    return
  end
  if s ~= S or not armed then return end
  local now = memory.read_s8(S + 4, BUS) .. ";" .. i32(S + 0x48)
  if now ~= last then
    log:write("S;", emu.framecount(), ";", now, "\n")
    last = now
  end
end, 0x020F5050, "RoboIn")

local mode, seen_one = nil, false
event.on_bus_exec(function()
  mode = reg(1)
  if mode == 1 then seen_one = true end
end, 0x020E8E64, "Modes")

local function read_text(addr)
  local chars = {}
  for i = 0, 31 do
    local c = memory.read_u8(addr + i, BUS)
    if c == 0 then break end
    chars[#chars + 1] = string.char(c)
  end
  return table.concat(chars)
end
event.on_bus_exec(function()
  if log and reg(0) == 10 then log:write("L;", emu.framecount(), ";", read_text(reg(1)), "\n") end
end, 0x02096A20, "LoadPerform")

local function play(name, keys, frames)
  log:write("#;", name, ";", emu.framecount(), "\n")
  for _ = 1, frames do
    joypad.set(keys)
    emu.frameadvance()
  end
end

-- Les déroulés des scènes.
local function releve2()
  play("repos", {}, 10)
  play("L bref", { L = true }, 2)
  play("après L bref", {}, 200)
  play("L bref 2", { L = true }, 2)
  play("entre deux", {}, 10)
  play("L bref 3", { L = true }, 2)
  play("après deux L", {}, 200)
  play("L tenu", { L = true }, 30)
  play("après L tenu", {}, 200)
end

-- Un L bref, puis `frames` images.
local function one(frames)
  return function()
    play("repos", {}, 10)
    play("L bref", { L = true }, 2)
    play("après L", {}, frames)
  end
end

-- Trois L brefs rapprochés : le troisième trouve deux pods en vol (0x0A0 = 2).
local function three()
  play("repos", {}, 10)
  for k = 1, 3 do
    play("L bref " .. k, { L = true }, 2)
    play("après L " .. k, {}, 12)
  end
  play("après", {}, 250)
end

-- L bref, puis l'adversaire déplacé de côté (le pod doit virer, ou finir sa vie).
local function sidestep()
  play("repos", {}, 10)
  play("L bref", { L = true }, 2)
  play("vol", {}, 20)
  for i, c in ipairs(at(-20, 35)) do memory.write_s32_le(S2 + 0x70 + 4 * (i - 1), c, BUS) end
  play("adversaire déplacé", {}, 300)
end

-- Un grand saut (A tenu 20 images, comme jump_trace.lua), puis L en l'air. Un A de 2 images
-- ne fait qu'un petit saut, déjà retombé (état 17, reprise) 8 images plus tard.
local function airborne()
  play("repos", {}, 10)
  play("A tenu", { A = true }, 20)
  play("L en l'air", { L = true }, 2)
  play("après L", {}, 300)
end

-- L tenu 40 images (charge ?), puis relâché.
local function charged()
  play("repos", {}, 10)
  play("L tenu", { L = true }, 40)
  play("après L", {}, 300)
end

-- (nom, fichier, pod, nous, adversaire, déroulé)
local SCENES = {
  { "releve2", "pod_trace.log", "pod001", at(-70, 15), at(-30, 15), releve2 },
  { "standard", "pod_standard.log", "pod001", at(-70, 15), at(-30, 15), three },
  { "virage", "pod_virage.log", "pod001", at(-70, 15), at(-30, 15), sidestep },
  -- Le muret x ∈ [−50, −46], z ∈ [20, 50] entre les Robos (EXP-028) : glissement.
  { "mur", "pod_mur.log", "pod001", at(-56, 35), at(-20, 35), one(250) },
  -- PO_SPEED_D : rebond, élan de 0 pas au sol.
  { "rebond", "pod_rebond.log", "pod004", at(-56, 35), at(-20, 35), one(250) },
  { "air", "pod_air.log", "pod001", at(-70, 15), at(-30, 15), airborne },
  -- PO_SEEKER_F : pause de 3 pas, virage de 3°, vie de 240 pas.
  { "seeker", "pod_seeker.log", "pod002", at(-70, 15), at(-30, 15), one(560) },
  -- PO_SIDWAY_F : éventail de 2 (ouverture d'un demi-tour).
  { "sidway", "pod_sidway.log", "pod029", at(-70, 15), at(-30, 15), one(300) },
  -- PO_WALL : éventail de 3, vie de 8 pas.
  { "wall", "pod_wall.log", "pod025", at(-70, 15), at(-30, 15), one(200) },
  -- PO_REFLE : éventail de 3 (un quart de tour), rebond, virage nul.
  { "refle", "pod_refle.log", "pod026", at(-70, 15), at(-30, 15), one(300) },
  -- PO_CHARGE : 0x0F4 = 1, 30 pas de charge.
  { "charge", "pod_charge.log", "pod054", at(-70, 15), at(-30, 15), charged },
}

local function wanted(name)
  if POD_ONLY == nil then return true end
  for _, only in ipairs(POD_ONLY) do
    if only == name then return true end
  end
  return false
end

for _, scene in ipairs(SCENES) do
  local name, file, pod, ours, foe, script = table.unpack(scene, 1, 6)
  if wanted(name) then
    armed, inside, last = false, false, nil
    mode, seen_one = nil, false
    log = assert(io.open(OUT_DIR .. file, "w"))
    log:write("#;scène;", name, ";", pod, "\n")
    assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
    equip_pod(pod)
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
    for i, c in ipairs(ours) do memory.write_s32_le(S + 0x70 + 4 * (i - 1), c, BUS) end
    for i, c in ipairs(foe) do memory.write_s32_le(S2 + 0x70 + 4 * (i - 1), c, BUS) end
    for _ = 1, 30 do emu.frameadvance() end
    armed = true
    script()
    log:write("#;fin;", emu.framecount(), "\n")
    armed = false
    log:close()
    log = nil
  end
end
client.exit()
