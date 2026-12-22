-- Phase 9, sous-étapes 3 + 4 (EXP-043, relevé 1) : le HUD quand notre Robo est touché
-- (secousse de l'écran du bas, « DANGER », notre étiquette). ROM USA. Lancé par l'assistant. Aucun
-- appel externe : tout est lu par le bus de l'ARM9.
--
-- Image : on laisse l'IA du vrai combat nous tirer dessus (manette vide, nous près d'elle), nos
-- PV écrits à 400 sur 1 000 : chaque coup fait secouer l'écran du bas, on passe sous le quart
-- (« DANGER »), puis le KO. À chaque tour, on note ce que le HUD du bas sait juste avant de se
-- dessiner, et ce qu'il a collé.
--
-- end_film.lua (une scène, « touche ») sans ses captures, plus :
--   D;image;H;mots H+0xE0..0xFF;mots rec0 H+0x3C..0x5B;mots H+0x320..0x32F;lecteur 0 du bas
--     (0x54 octets, [H + 0x5F4]) ; nombre de lecteurs du bas (u16 [[H + 0x5E4]])
--                                         entrée de HudDrawLower (0x020FF364), hex
--   B;image;octets                        OAM du bas, cases 4 à 66 (0x07000420, 504 octets), quand
--                                         elle change
--   O;image;octets                        OAM du haut, cases 40 à 125 (0x07000140), quand elle
--                                         change
--   G;image;MASTER_BRIGHT A;MASTER_BRIGHT B   quand ils changent
--   S;image;fichier                       capture des deux écrans : les 12 images qui suivent un
--                                         changement de nos PV (la secousse dure 5 tours), et une
--                                         image sur 8 tant que nos PV sont au quart ou moins
-- Sortie : traces/hurt_hud/hurt_hud.log, captures traces/hurt_hud/touche_<image>.png ; journal
-- d'end_film : traces/hurt_hud/hurt_hud_film.log. Le dossier traces/hurt_hud/ doit exister.
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/hurt_hud.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local DIR = "C:/hadron/traces/hurt_hud/"
local S = 0x021C0614
local COMBAT = 0x021C9A3C
local MAX_SHOTS = 1500

local out = assert(io.open(DIR .. "hurt_hud.log", "w"))
local function hex_bytes(addr, len)
  local bytes = memory.read_bytes_as_array(addr, len, BUS)
  local t = {}
  for i = 1, #bytes do t[i] = string.format("%02X", bytes[i]) end
  return table.concat(t)
end
local function u32(addr) return memory.read_u32_le(addr, BUS) end

local started = false     -- la scène est chargée (avant : un autre programme aux adresses)
local last_hp = nil
local shoot_until = -1
local shots = 0
local last_low, last_top, last_regs = nil, nil, nil

-- HudDrawLower (H, OAM, …) : ce que le bas sait avant de se dessiner.
event.on_bus_exec(function()
  if not started then return end
  local h = emu.getregister("ARM9 r0")
  local objects = u32(h + 0x5F4)
  local count = memory.read_u16_le(u32(h + 0x5E4), BUS)
  out:write("D;", emu.framecount(), ";", string.format("%08X", h), ";",
    hex_bytes(h + 0xE0, 0x20), ";", hex_bytes(h + 0x3C, 0x20), ";", hex_bytes(h + 0x320, 0x10),
    ";", hex_bytes(objects, 0x54), ";", count, "\n")
end, 0x020FF364, "HurtLower")

event.onframeend(function()
  if not started then return end
  local n = emu.framecount()
  local low = hex_bytes(0x07000420, 504)
  if low ~= last_low then
    out:write("B;", n, ";", low, "\n")
    last_low = low
  end
  local top = hex_bytes(0x07000140, 688)
  if top ~= last_top then
    out:write("O;", n, ";", top, "\n")
    last_top = top
  end
  local regs = string.format("%04X;%04X", memory.read_u16_le(0x0400006C, BUS),
    memory.read_u16_le(0x0400106C, BUS))
  if regs ~= last_regs then
    out:write("G;", n, ";", regs, "\n")
    last_regs = regs
  end
  local hp = memory.read_s32_le(S + 0x34, BUS)
  if last_hp ~= nil and hp ~= last_hp then shoot_until = n + 12 end
  last_hp = hp
  local danger = hp <= 250 and n % 8 == 0
  if shots < MAX_SHOTS and (n <= shoot_until or danger) then
    local file = DIR .. "touche_" .. n .. ".png"
    client.screenshot(file)
    out:write("S;", n, ";", file, "\n")
    shots = shots + 1
  end
end, "HurtFrame")

local load = savestate.load
pcall(function()
  savestate.load = function(...)
    local r = load(...)
    started = true
    last_hp, shoot_until, shots = nil, -1, 0
    last_low, last_top, last_regs = nil, nil, nil
    out:write("#;scène;touche;", emu.framecount(), "\n")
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

END_SCENES = {
  { name = "touche", foe_hp = nil, our_hp = 400, mute = false },
}
END_QUIET = 3
END_SECONDS = 3
END_SHOTS = false
END_LOG = "../hurt_hud/hurt_hud_film.log"
dofile("C:/hadron/tools/bizhawk-lua/end_film.lua")
