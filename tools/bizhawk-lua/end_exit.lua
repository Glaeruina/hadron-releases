-- Phase 9, sous-étapes 3 + 4 (EXP-041, relevé 11) : ce qui suit A à la fin du combat (fondu de
-- sortie), la défaite sans reprise permise, l'égalité. ROM USA. Lancé par l'assistant. Aucun appel
-- externe : tout est lu par le bus de l'ARM9.
--
-- Image : on rejoue la fin du combat dans cinq situations et on regarde comment l'écran devient
-- noir à la sortie : quels registres le jeu écrit (guets d'écriture : MASTER_BRIGHT, BLDCNT,
-- BLDALPHA, BLDY des deux moteurs), où en sont la scène de fin et son panneau, et une capture à
-- chaque image autour de chaque touche.
--
-- end_film.lua, avec ses touches après le KO (END_INPUT) et cinq scènes :
--   parfaite_a   : victoire (adversaire à 1 PV, IA muette), A à KO + 2100 (panneau fini) ;
--   defaite_yes  : défaite (nos PV à 1), A à KO + 960 (« Yes » choisi d'abord) ;
--   defaite_no   : défaite, droite à KO + 900 (« No »), A à KO + 960 ;
--   defaite_sans : défaite, [[info + 0x18] + 0x2C] écrit à 0 à l'entrée d'EndPanelCreate
--                  (0x02010728, info = r1) : pas de reprise permise (P + 0x1C = 0, état 14) ;
--                  A toutes les 2 s à partir de KO + 900 ;
--   egalite      : nos PV et ceux de l'adversaire écrits à 0 dans la même image (au chargement),
--                  A toutes les 2 s à partir de KO + 1500.
--
-- Sortie : traces/end_exit/end_exit.log (le dossier doit exister) ; journal d'end_film :
-- traces/end_exit/end_exit_film.log.
--   #;scène;nom;image
--   X;image;adresse;valeur;taille        écriture d'un registre guetté (hex)
--   R;image;MB A;MB B;DISPCNT A;DISPCNT B   à la fin de chaque image où ils changent (hex)
--   Z;image;octets                       l'objet scène, +0x2100 à +0x218B, quand il change (hex)
--   P;image;P + 0x00..0x2F               le panneau (entrée d'EndPanelUpdate, 0x02010670, r0),
--                                        quand il change (hex)
--   C;image;quoi                         fait du script (écriture du drapeau de reprise)
--   S;image;fichier                      capture (256 × 384), chaque image de touche − 4 à + 90,
--                                        et une image sur 30 du verdict à la fin
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/end_exit.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local DIR = "C:/hadron/traces/end_exit/"
local S = 0x021C0614
local S2 = 0x021C40E0
-- EXIT_SCENES (noms à jouer) et EXIT_LOG : posés par un script d'appel (end_exit_no.lua).
local out = assert(io.open(DIR .. (EXIT_LOG or "end_exit.log"), "w"))
local scene_name = "?"
local index = 0
local scene_obj = nil
local last_z, last_p, last_r = nil, nil, nil
local key_at = {}        -- images (depuis le KO) des touches
local ko_frames = -1
local verdict_at = nil

local function hex_bytes(addr, len)
  local bytes = memory.read_bytes_as_array(addr, len, BUS)
  local t = {}
  for i = 1, #bytes do t[i] = string.format("%02X", bytes[i]) end
  return table.concat(t)
end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function h16(a) return string.format("%04X", memory.read_u16_le(a, BUS)) end
local function h32(a) return string.format("%08X", memory.read_u32_le(a, BUS)) end

local ALL = {
  { name = "parfaite_a", foe_hp = 1, our_hp = nil, mute = true },
  { name = "defaite_yes", foe_hp = nil, our_hp = 1, mute = false },
  { name = "defaite_no", foe_hp = nil, our_hp = 1, mute = false },
  { name = "defaite_sans", foe_hp = nil, our_hp = 1, mute = false },
  { name = "egalite", foe_hp = 0, our_hp = 0, mute = true },
}
local SCENES = {}
for _, sc in ipairs(ALL) do
  local keep = EXIT_SCENES == nil
  for _, n in ipairs(EXIT_SCENES or {}) do
    if n == sc.name then keep = true end
  end
  if keep then SCENES[#SCENES + 1] = sc end
end

-- Les registres guettés (écritures) : MASTER_BRIGHT, BLDCNT, BLDALPHA, BLDY des deux moteurs.
for _, base in ipairs({ 0x04000000, 0x04001000 }) do
  for _, off in ipairs({ 0x6C, 0x50, 0x52, 0x54 }) do
    local addr = base + off
    event.on_bus_write(function(_, value)
      if verdict_at == nil then return end
      out:write("X;", emu.framecount(), ";", string.format("%08X", addr), ";",
        string.format("%X", value or 0), "\n")
    end, addr, "ExitReg" .. string.format("%X", addr))
  end
end

-- La scène de fin (EndSceneStep, r0) : son objet.
event.on_bus_exec(function()
  scene_obj = emu.getregister("ARM9 r0")
end, 0x0200D684, "ExitScene")

-- Le panneau (EndPanelUpdate, r0).
event.on_bus_exec(function()
  local p = emu.getregister("ARM9 r0")
  local s = hex_bytes(p, 0x30)
  if s ~= last_p then
    out:write("P;", emu.framecount(), ";", s, "\n")
    last_p = s
  end
end, 0x02010670, "ExitPanel")

-- La création du panneau : pas de reprise permise dans la scène defaite_sans.
event.on_bus_exec(function()
  if scene_name ~= "defaite_sans" then return end
  local info = emu.getregister("ARM9 r1")
  local desc = u32(info + 0x18)
  out:write("C;", emu.framecount(), ";drapeau de reprise ", h32(desc + 0x2C), " → 0\n")
  memory.write_u32_le(desc + 0x2C, 0, BUS)
end, 0x02010728, "ExitCreate")

event.on_bus_exec(function()
  if verdict_at == nil then verdict_at = emu.framecount() end
end, 0x020E8410, "ExitVerdict")

event.onframeend(function()
  if verdict_at == nil then return end
  local n = emu.framecount()
  local r = table.concat({ h16(0x0400006C), h16(0x0400106C), h32(0x04000000), h32(0x04001000) }, ";")
  if r ~= last_r then
    out:write("R;", n, ";", r, "\n")
    last_r = r
  end
  if scene_obj ~= nil then
    local z = hex_bytes(scene_obj + 0x2100, 0x8C)
    if z ~= last_z then
      out:write("Z;", n, ";", z, "\n")
      last_z = z
    end
  end
  local shoot = (n - verdict_at) % 30 == 0
  for _, k in ipairs(key_at) do
    if ko_frames >= k - 4 and ko_frames <= k + 90 then shoot = true end
  end
  if shoot then
    local file = DIR .. scene_name .. "_" .. n .. ".png"
    client.screenshot(file)
    out:write("S;", n, ";", file, "\n")
  end
end, "ExitFrame")

-- Les touches après le KO.
END_INPUT = function(name, frames)
  ko_frames = frames
  local keys = {}
  local function at(f, key)
    if frames == f then
      keys[key] = true
      key_at[#key_at + 1] = f
    end
  end
  if name == "parfaite_a" then
    at(2100, "A")
  elseif name == "defaite_yes" then
    at(960, "A")
  elseif name == "defaite_no" then
    -- Droite tenue deux images (relevé 11 : un appui d'une seule image entre deux tours est
    -- perdu, le choix n'avait pas basculé).
    at(900, "Right")
    if frames == 901 then keys.Right = true end
    at(960, "A")
  elseif name == "defaite_sans" then
    if frames >= 900 and (frames - 900) % 120 == 0 then at(frames, "A") end
  elseif name == "egalite" then
    if frames >= 1500 and (frames - 1500) % 120 == 0 then at(frames, "A") end
  end
  return keys
end

local load = savestate.load
pcall(function()
  savestate.load = function(...)
    index = index + 1
    scene_name = SCENES[index] and SCENES[index].name or "?"
    scene_obj, last_z, last_p, last_r = nil, nil, nil, nil
    key_at, ko_frames, verdict_at = {}, -1, nil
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

END_SCENES = SCENES
END_QUIET = 1000
END_SECONDS = 42
END_SHOTS = false
END_LOG = EXIT_FILM or "../end_exit/end_exit_film.log"
dofile("C:/hadron/tools/bizhawk-lua/end_film.lua")
