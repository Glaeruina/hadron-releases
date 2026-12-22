-- Phase 5, sous-étape 5 (EXP-017, relevé 20) : la seconde vue de caméra. Select bascule
-- entre la vue de dessus (mode 4) et la vue derrière notre Robo (glossaire, « Commandes »).
-- On veut savoir quel mode d'UpdateCamera (0x020E8FB4, ov2) prend le relais, qui le choisit,
-- et relever sa fiche pas à pas pour la reproduire. Sans personne devant. ROM USA.
--
-- Départ : combat-depart.State (menu du garage) ; R ouvre l'arène de test. Puis : attente,
-- Select (vue derrière le Robo), marche dans plusieurs directions et un saut, Select (retour
-- à la vue de dessus), marche, attente.
--
-- Sortie : traces/select_trace.log (décimaux signés) :
--   K;image;tenues                                        lecture de la manette du combat
--   P;image                                               début d'un pas (CombatTick)
--   C;image;cam;mode;appelant;borne1;borne2;A(4);B(4);38 mots   entrée d'UpdateCamera
--   D;image;cam;38 mots                                   sortie d'UpdateCamera
--   #;repère;image                                        repères du parcours
-- et des captures traces/select_trace_<repère>.png.
--
-- Lancement (par l'assistant) :
--   EmuHawk.exe --fullscreen --lua=...\select_trace.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/select_trace.log"
local SHOTS = "C:/hadron/traces/select_trace_"
local BUS = "ARM9 System Bus"

local U, D, L, R = { Up = true }, { Down = true }, { Left = true }, { Right = true }
local SELECT = { Select = true }

-- Parcours. « shot » = capture d'écran + repère dans la trace.
-- Select tenu 4 images : la manette du combat n'est lue qu'une image sur deux (H-029).
-- Rafales courtes, chacune suivie de son contraire, pour rester loin des murs (Phase 6).
local SEQUENCE = {
  { {}, 60 }, { shot = "dessus" },
  { SELECT, 4 }, { {}, 60 }, { shot = "derriere" },
  { U, 10 }, { D, 10 }, { L, 10 }, { R, 10 }, { {}, 30 }, { shot = "derriere-marche" },
  { { A = true }, 10 }, { {}, 40 },
  { {}, 120 }, { shot = "derriere-attente" },
  { SELECT, 4 }, { {}, 60 }, { shot = "retour" },
  { U, 10 }, { D, 10 }, { {}, 60 },
}

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function u32(addr) return memory.read_u32_le(addr, BUS) end
local function i32(addr) return s32(u32(addr)) end
local function words(addr)
  local out = {}
  for i = 0, 0x98 - 4, 4 do out[#out + 1] = i32(addr + i) end
  return table.concat(out, ";")
end
local function robo(addr)
  return table.concat({ i32(addr + 0x70), i32(addr + 0x74), i32(addr + 0x78), i32(addr + 0x324) }, ";")
end

local dest = nil
event.on_bus_exec(function() dest = reg(1) end, 0x02027F30, "PadIn")
event.on_bus_exec(function()
  if dest == nil then return end
  log:write("K;", emu.framecount(), ";", memory.read_u16_le(dest + 4, BUS), "\n")
  dest = nil
end, 0x02028068, "PadOut")
event.on_bus_exec(function() log:write("P;", emu.framecount(), "\n") end, 0x020E9638, "Step")

local current = nil
event.on_bus_exec(function()
  local cam, mode, obj, a = reg(0), reg(1), reg(2), reg(3)
  local base = u32(obj)
  log:write(table.concat({ "C", emu.framecount(), cam, mode, string.format("%08X", reg(14) - 4),
    memory.read_u16_le(base + 0x168, BUS), memory.read_u16_le(base + 0x16A, BUS),
    robo(a), robo(u32(reg(13))), words(cam) }, ";"), "\n")
  current = cam
end, 0x020E8FB4, "CameraIn")
event.on_bus_exec(function()
  if current == nil then return end
  log:write(table.concat({ "D", emu.framecount(), current, words(current) }, ";"), "\n")
  current = nil
end, 0x020E959C, "CameraOut")

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
joypad.set({ R = true })
emu.frameadvance()
joypad.set({ R = true })
emu.frameadvance()
for _ = 1, 600 do emu.frameadvance() end
log:write("#;début;", emu.framecount(), "\n")
for _, move in ipairs(SEQUENCE) do
  if move.shot then
    log:write("#;", move.shot, ";", emu.framecount(), "\n")
    client.screenshot(SHOTS .. move.shot .. ".png")
  else
    for _ = 1, move[2] do
      joypad.set(move[1])
      emu.frameadvance()
    end
  end
end
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
