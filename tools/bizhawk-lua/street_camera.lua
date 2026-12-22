-- Phase 8, sous-étape 6, palier 1 (EXP-036, relevé 3) : la caméra des arènes sans lancement
-- (mode 6, jamais lu avant), depuis le garage, nom de la fiche réécrit au vol (comme
-- stage_world.lua). ROM USA. Lancé par l'assistant.
--
-- Scènes : pour chaque arène, « rien » (personne ne touche à rien) ; pour stage037 aussi
-- « select » (Select tenu 4 images, 300 images après R : la manette du combat n'est lue qu'une image sur deux, H-029 ; 2 images, à 150 puis 300, ne basculaient pas) ; témoin : stage018 « select ».
-- Référence : stage018 (le garage, mode 4).
--
-- Sortie : traces/street_camera.log (format des lignes C et E de launch_film.lua) :
--   C;scène;image;-;cam;mode;objet;borne1;borne2;-;-;A.x;A.y;A.z;A.h;B.x;B.y;B.z;B.h;
--     38 mots de la fiche (décimal)                 entrée d'UpdateCamera
--   E;scène;image;cam;38 mots de la fiche (décimal)       sortie d'UpdateCamera
--   #;scène;repère;image
-- La scène s'appelle <arène>_<nom> (stage037_rien…).

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/street_camera.log"
local BUS = "ARM9 System Bus"
local CAMERA, CAMERA_OUT = 0x020E8FB4, 0x020E959C
local FRAMES = 450

local SCENES = {
  { "stage018", "rien" }, { "stage018", "select" }, { "stage037", "rien" }, { "stage037", "select" },
  { "stage030", "rien" }, { "stage047", "rien" },
}

local log = assert(io.open(OUT, "w"))
local scene_name, arena = "?", "stage018"
local function write(tag, ...)
  log:write(table.concat({ tag, scene_name, emu.framecount(), ... }, ";"), "\n")
end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function u16(a) return memory.read_u16_le(a, BUS) end
local function words(addr, size)
  local out = {}
  for k = 0, size / 4 - 1 do out[#out + 1] = s32(addr + 4 * k) end
  return table.concat(out, ";")
end
local function read_text(addr)
  local chars = {}
  for i = 0, 15 do
    local c = memory.read_u8(addr + i, BUS)
    if c == 0 then break end
    chars[#chars + 1] = string.char(c)
  end
  return table.concat(chars)
end

-- La fiche de l'arène (LoadPerformFile, catégorie 12) : stage018 devient l'arène relevée.
event.on_bus_exec(function()
  if reg(0) ~= 12 or arena == "stage018" then return end
  local name = read_text(reg(1))
  for i = 0, #arena do
    local c = (i < #arena) and string.byte(arena, i + 1) or 0
    memory.write_u8(reg(1) + i, c, BUS)
  end
  write("#", "fiche " .. name .. " -> " .. arena)
end, 0x02096A20, "LoadPerform")

local function robo(addr)
  return table.concat({ s32(addr + 0x70), s32(addr + 0x74), s32(addr + 0x78), s32(addr + 0x324) }, ";")
end
local current = nil
event.on_bus_exec(function()
  local cam, mode, obj, a = reg(0), reg(1), reg(2), reg(3)
  local b = u32(reg(13))
  local base = u32(obj)
  write("C", "-", hex(cam), mode, hex(obj), u16(base + 0x168), u16(base + 0x16A), "-", "-",
    robo(a), robo(b), words(cam, 0x98))
  current = cam
end, CAMERA, "CameraIn")
event.on_bus_exec(function()
  if current == nil then return end
  write("E", hex(current), words(current, 0x98))
  current = nil
end, CAMERA_OUT, "CameraOut")

for _, scene in ipairs(SCENES) do
  arena = scene[1]
  scene_name = scene[1] .. "_" .. scene[2]
  current = nil
  assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
  write("#", "départ")
  joypad.set({ R = true })
  emu.frameadvance()
  joypad.set({ R = true })
  emu.frameadvance()
  for frame = 1, FRAMES do
    if scene[2] == "select" and (frame >= 300 and frame <= 303) then
      joypad.set({ Select = true })
    end
    emu.frameadvance()
  end
  write("#", "fin")
end
log:close()
client.exit()
