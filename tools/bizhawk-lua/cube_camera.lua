-- Phase 8, sous-étape 5, palier 5, pas 5a (EXP-034, relevé 8) : les caméras du lancement, de
-- l'intro jusqu'au combat. Relevé de reconnaissance, léger. ROM USA. Lancé par l'assistant.
--
-- Lu dans le code : chaque gestionnaire de phase appelle UpdateCameras (0x020E8E64, monde,
-- mode du joueur 1, mode du joueur 2), qui appelle UpdateCamera (0x020E8FB4) pour les deux
-- fiches : r0 = fiche (0x98 octets), r1 = mode, r2 = objet (monde + 0x7598), r3 = Robo A,
-- [sp] = Robo B. Sortie unique : 0x020E959C.
--
-- Scènes, depuis vrai-combat-depart.State : rien (A martelé 2/2 dans le dé), a_intro (A aux
-- images 10 et 11 de l'intro), gauche (visée à gauche), sans_a (aucune touche) ; de Start
-- jusqu'à 200 images après la sortie des deux Robos.
--
-- Sortie : traces/cube_camera.log (nombres décimaux signés, sauf adresses en hexadécimal)
--   T;scène;image;tour;phase                         au début de chaque tour (0x020E6824)
--   C;scène;image;phase;cam;mode;objet;borne1;borne2;horloge anim;longueur anim;
--     A.x;A.y;A.z;A.h;B.x;B.y;B.z;B.h;38 mots de la fiche     à l'entrée d'UpdateCamera
--   E;scène;image;cam;38 mots de la fiche                   à la sortie
--   W;scène;image;phase;cam;champ;valeur;pc;lr     écriture de l'inclinaison voulue (+0x78) ou
--                                                  de la vitesse du lacet (+0x88)
--   #;scène;repère;image
-- puis « O;écrivain;appelant;phase;nombre » pour chaque instruction qui écrit l'œil (+0x14).
--   (h = [Robo + 0x324] ; horloge et longueur de l'animation de l'objet, lues seulement si le
--    pointeur [objet + 0x174 + 0x68] est en mémoire principale, sinon « - »)

local STATE = "C:/Emulators/BizHawk/NDS/State/vrai-combat-depart.State"
local OUT = "C:/hadron/traces/cube_camera.log"
local BUS = "ARM9 System Bus"
local SWITCH, CAMERA, CAMERA_OUT = 0x020E6824, 0x020E8FB4, 0x020E959C
local CUBES, MATCH_START, ROBO_SIZE_AT = 0x020EE770, 0x020E747C, 0x020E78B0
local MAX_FRAMES = 3500
local AFTER_EXIT = 200

local log = assert(io.open(OUT, "w"))
local scene_name = "?"
local function write(tag, ...)
  log:write(table.concat({ tag, scene_name, emu.framecount(), ... }, ";"), "\n")
end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function s16(a) return memory.read_s16_le(a, BUS) end
local function u16(a) return memory.read_u16_le(a, BUS) end
local function s8(a) return memory.read_s8(a, BUS) end
local function in_ram(p) return p >= 0x02000000 and p < 0x02400000 end

local function words(addr)
  local bytes = memory.read_bytes_as_array(addr, 0x98, BUS)
  local out = {}
  for k = 0, 0x98 / 4 - 1 do
    local i = 4 * k + 1
    local v = bytes[i] | (bytes[i + 1] << 8) | (bytes[i + 2] << 16) | (bytes[i + 3] << 24)
    if v >= 0x80000000 then v = v - 0x100000000 end
    out[#out + 1] = v
  end
  return table.concat(out, ";")
end
local function robo(addr)
  return table.concat({ s32(addr + 0x70), s32(addr + 0x74), s32(addr + 0x78), s32(addr + 0x324) }, ";")
end

local phase_at, robos, M, pad_reads = nil, {}, nil, 0
local function phase() return phase_at and s32(phase_at) or -1 end

event.on_bus_exec(function()
  local base = reg(0)
  robos = { base, base + u32(ROBO_SIZE_AT) }
end, MATCH_START, "MatchStart")
event.on_bus_exec(function() M = reg(0) end, CUBES, "Cubes")
event.on_bus_exec(function()
  phase_at = reg(9)
  write("T", u32(reg(13) + 0x124), phase())
end, SWITCH, "PhaseSwitch")

-- Guets d'écriture posés à la première rencontre de chaque fiche (deux fiches de combat).
local current, watched, eye_writers = nil, {}, {}
local function watch(cam)
  if watched[cam] then return end
  watched[cam] = true
  event.on_bus_write(function()
    local key = string.format("%08X;%08X;%d", reg(15), reg(14), phase())
    eye_writers[key] = (eye_writers[key] or 0) + 1
  end, cam + 0x14, string.format("Eye%08X", cam))
  event.on_bus_write(function()
    write("W", phase(), hex(cam), "+78", u16(cam + 0x78), hex(reg(15)), hex(reg(14)))
  end, cam + 0x78, string.format("Tilt%08X", cam))
  event.on_bus_write(function()
    write("W", phase(), hex(cam), "+88", s16(cam + 0x88), hex(reg(15)), hex(reg(14)))
  end, cam + 0x88, string.format("Yaw%08X", cam))
end

event.on_bus_exec(function()
  local cam, mode, obj, a = reg(0), reg(1), reg(2), reg(3)
  local b = u32(reg(13))
  local base = u32(obj)
  local clock, length = "-", "-"
  local anim = u32(obj + 0x174 + 0x68)
  if in_ram(anim) then
    clock = s32(anim)
    local header = u32(anim + 8)
    if in_ram(header) then length = u16(header + 4) end
  end
  write("C", phase(), hex(cam), mode, hex(obj), u16(base + 0x168), u16(base + 0x16A), clock, length,
    robo(a), robo(b), words(cam))
  current = cam
  watch(cam)
end, CAMERA, "CameraIn")
event.on_bus_exec(function()
  if current == nil then return end
  write("E", hex(current), words(current))
  current = nil
end, CAMERA_OUT, "CameraOut")

event.on_bus_exec(function() pad_reads = pad_reads + 1 end, 0x02027F30, "PadIn")

local function flag(n) return robos[n] and s8(robos[n] + 2) or nil end

local function run(name, aim, a_intro, mash)
  scene_name = name
  phase_at, robos, M, pad_reads, current = nil, {}, nil, 0, nil
  assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
  write("#", "départ")
  local frame = 0
  local function advance(keys)
    if keys then joypad.set(keys) end
    emu.frameadvance()
    frame = frame + 1
  end
  advance({ Start = true })
  advance({ Start = true })
  while pad_reads == 0 and frame < MAX_FRAMES do advance(nil) end
  local first = frame
  write("#", "première lecture de manette")
  local k, out_at = 0, nil
  while frame < MAX_FRAMES do
    if flag(1) == 3 and flag(2) == 3 and not out_at then
      out_at = frame
      write("#", "deux Robos sortis")
    end
    if out_at and frame - out_at >= AFTER_EXIT then break end
    local keys = {}
    if aim and (M == nil or s32(M + 0x454) < 5) then keys[aim] = true end
    if a_intro and frame - first >= 10 and frame - first < 12 then keys.A = true end
    if mash and flag(1) == 2 then
      if mash(k) then keys.A = true end
      k = k + 1
    end
    advance(keys)
  end
  write("#", "fin")
end

local function mash_2_2(k) return (k % 4) < 2 end

run("rien", nil, false, mash_2_2)
run("a_intro", nil, true, mash_2_2)
run("gauche", "Left", false, mash_2_2)
run("sans_a", nil, false, nil)
for key, n in pairs(eye_writers) do log:write("O;", key, ";", n, "\n") end
log:close()
client.exit()
