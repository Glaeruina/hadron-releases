-- Phase 9, sous-étape 4 (EXP-041, palier B) : la caméra de la scène de fin, pas à pas. ROM USA.
-- Lancé par l'assistant. Aucun appel externe.
--
-- Image : end_film.lua (vrai coup de grâce), en victoire parfaite puis en défaite, sans
-- captures ; à chaque entrée de la mise en scène de fin (0x0200D684, une fois par pas de la
-- scène), on note où en est la caméra : son étape, son compteur, l'image du rail (os
-- msh_camera de stageNNN_WIN / stageXXX_DOW), le bloc caméra de la scène, et les matrices
-- globales de caméra et de projection de la bibliothèque 3D.
--
-- Sortie : traces/end_film/end_camera.log (le journal d'end_film : end_camera_film.log)
--   #;scène;nom;image                  (une ligne par scène, recopiée d'end_film)
--   E;image;scène;obj;étape +0x2164;compteur +0x2168;+0x2138;+0x213C;+0x2174;+0x2178;
--     +0x2180;image du rail [[obj + 0x59C]];bloc caméra obj + 0x2094 (10 mots);
--     obj + 0x2140..0x2158 (7 mots);caméra globale 0x020DE2A8 (12 mots);
--     projection 0x020DE264 (16 mots)
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/end_camera.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
-- CAMERA_LOG, CAMERA_SCENES, CAMERA_FILM : posés par un script d'appel (end_egalite_camera.lua).
local out = assert(io.open(CAMERA_LOG or "C:/hadron/traces/end_film/end_camera.log", "w"))
local function i32(addr) return memory.read_s32_le(addr, BUS) end
local function words(addr, n)
  local t = {}
  for k = 0, n - 1 do t[#t + 1] = i32(addr + 4 * k) end
  return table.concat(t, ";")
end

event.on_bus_exec(function()
  local obj = emu.getregister("ARM9 r0")
  local anim = memory.read_u32_le(obj + 0x59C, BUS)
  local frame = (anim >= 0x02000000 and anim < 0x02400000) and i32(anim) or 0
  out:write(table.concat({ "E", emu.framecount(), END_SCENE_NAME or "?",
    string.format("%08X", obj), i32(obj + 0x2164), i32(obj + 0x2168), i32(obj + 0x2138),
    i32(obj + 0x213C), i32(obj + 0x2174), i32(obj + 0x2178), i32(obj + 0x2180), frame,
    words(obj + 0x2094, 10), words(obj + 0x2140, 7), words(0x020DE2A8, 12),
    words(0x020DE264, 16) }, ";"), "\n")
end, 0x0200D684, "EndScene")

-- Le nom de la scène en cours : savestate.load est appelé par end_film au début de chacune,
-- juste avant sa ligne « #;scène » ; on suit l'ordre de END_SCENES.
END_SCENES = CAMERA_SCENES or {
  { name = "parfaite", foe_hp = 1, our_hp = nil, mute = true },
  { name = "defaite", foe_hp = nil, our_hp = 1, mute = false },
}
local index = 0
local load = savestate.load
pcall(function()
  savestate.load = function(...)
    index = index + 1
    END_SCENE_NAME = END_SCENES[index] and END_SCENES[index].name or "?"
    out:write("#;scène;", END_SCENE_NAME, ";", emu.framecount(), "\n")
    return load(...)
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
END_LOG = CAMERA_FILM or "end_camera_film.log"
dofile("C:/hadron/tools/bizhawk-lua/end_film.lua")
