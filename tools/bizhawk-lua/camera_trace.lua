-- Phase 5, EXP-017 (relevé 12) : la caméra du combat (UpdateCamera, 0x020E8FB4, ov2), pour
-- la reproduire au bit près dans `hadron-sim`. Sans personne devant. ROM USA.
--
-- Départ : combat-depart.State (menu du garage) ; R ouvre l'arène de test ; le Robo marche
-- ensuite dans toutes les directions (comme atan2_trace.lua).
--
-- À l'entrée de UpdateCamera : r0 = fiche caméra (0x98 octets), r1 = mode, r2 = un objet dont
-- [r2] + 0x168 / 0x16A (u16) donne deux bornes, r3 = Robo A, [sp] = Robo B. La sortie unique
-- est 0x020E959C (« mov r0, #1 »).
--
-- Sortie : traces/camera_trace.log (nombres décimaux signés) :
--   C;image;cam;mode;borne1;borne2;A.x;A.y;A.z;A.h;B.x;B.y;B.z;B.h;38 mots de la fiche
--   D;image;cam;38 mots de la fiche          (à la sortie)
--   (h = [Robo + 0x324], hauteur ajoutée à la position par le mode 4)
-- puis « # écrivain;appelant;nombre » pour chaque instruction qui écrit l'œil (cam + 0x14).
--
-- Lancement (par l'assistant) :
--   EmuHawk.exe --fullscreen --lua=...\camera_trace.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/camera_trace.log"
local BUS = "ARM9 System Bus"
local CAMERA = 0x020E8FB4
local CAMERA_OUT = 0x020E959C

local SEQUENCE = {
  { {}, 60 },
  { { Up = true }, 90 }, { { Up = true, Right = true }, 60 }, { { Right = true }, 60 },
  { { Down = true, Right = true }, 60 }, { { Down = true }, 90 },
  { { Down = true, Left = true }, 60 }, { { Left = true }, 60 }, { { Up = true, Left = true }, 60 },
  { {}, 300 },
  { { A = true }, 20 }, { {}, 60 },
}
for _ = 1, 3 do
  for _, d in ipairs({ { Up = true }, { Right = true }, { Down = true }, { Left = true } }) do
    SEQUENCE[#SEQUENCE + 1] = { d, 40 }
  end
end
SEQUENCE[#SEQUENCE + 1] = { {}, 300 }

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function u32(addr) return memory.read_u32_le(addr, BUS) end
local function words(addr)
  local out = {}
  for i = 0, 0x98 - 4, 4 do out[#out + 1] = s32(u32(addr + i)) end
  return table.concat(out, ";")
end
local function robo(addr)
  return table.concat({ s32(u32(addr + 0x70)), s32(u32(addr + 0x74)), s32(u32(addr + 0x78)),
    s32(u32(addr + 0x324)) }, ";")
end

local current = nil
local watched = {}
local writers = {}
event.on_bus_exec(function()
  local cam, mode, obj, a = reg(0), reg(1), reg(2), reg(3)
  local b = u32(reg(13))
  local base = u32(obj)
  log:write(table.concat({ "C", emu.framecount(), cam, mode,
    memory.read_u16_le(base + 0x168, BUS), memory.read_u16_le(base + 0x16A, BUS),
    robo(a), robo(b), words(cam) }, ";"), "\n")
  current = cam
  if not watched[cam] then
    watched[cam] = true
    event.on_bus_write(function()
      local key = string.format("%08X;%08X", reg(15), reg(14))
      writers[key] = (writers[key] or 0) + 1
    end, cam + 0x14, string.format("Eye%08X", cam))
  end
end, CAMERA, "CameraIn")
event.on_bus_exec(function()
  if current == nil then return end
  log:write(table.concat({ "D", emu.framecount(), current, words(current) }, ";"), "\n")
  current = nil
end, CAMERA_OUT, "CameraOut")

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
joypad.set({ R = true })
emu.frameadvance()
joypad.set({ R = true })
emu.frameadvance()
for _ = 1, 600 do emu.frameadvance() end
for _, move in ipairs(SEQUENCE) do
  for _ = 1, move[2] do
    joypad.set(move[1])
    emu.frameadvance()
  end
end

for key, n in pairs(writers) do log:write("# ", key, ";", n, "\n") end
log:close()
client.exit()
