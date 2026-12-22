-- Phase 9, sous-étape 4 (EXP-041, palier C, pas C3e) : vérifier le barème du panneau des
-- résultats sur des cas jamais vus (demande du développeur). ROM USA. Lancé par l'assistant. Aucun
-- appel externe.
--
-- Image : on garde le combat rapide de la victoire parfaite (adversaire à 1 PV), mais on change
-- en mémoire, juste avant que le jeu ne juge, ce qu'on veut éprouver : le meilleur combo, la
-- classe du combat, le drapeau des pièces illégales. Puis on relève les fiches du jeu et tout
-- l'écran du bas (end_panel.lua).
--
-- Scènes (toutes : adversaire à 1 PV, son IA muette, nos rafales) :
--   combo    : meilleur combo écrit à 260 au KO (rang COMBO A) ;
--   combo2   : meilleur combo 1 234 (rang S, quatre chiffres), nos PV à 999 (pas de PERFECT) ;
--   classe   : classe du combat écrite à 5 au KO (`[0x021C0100 + 0xA8]`, lu par 0x020253C8) ;
--   illegale : drapeau « pièces illégales » écrit à 1 (`[sp + 0x7C]` du chef, lu en 0x0200C96C
--              et passé à la création du panneau 0x02010728).
-- Écritures : le combo dans l'objet combo de l'adversaire (`S2 + 0x39D0`, champ +4 : meilleur),
-- au premier passage en phase 6 (KO) ; le jugement (0x020014B4, 0x020253C8) vient après.
--
-- Sortie (dossier traces/end_checks/ à créer avant) :
--   end_checks.log : #;scène;nom ; X;image;scène;ce qui a été écrit (et la valeur d'avant) ;
--                    I;image;scène;info (0x80 octets);R (0x28 octets) à l'entrée du chef
--                    (0x0200C820) et 120 images plus tard ;
--   end_panel.log, captures et copies : comme end_panel.lua (relevé 8), dans ce dossier.
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" --fullscreen "--lua=C:/hadron/tools/bizhawk-lua/end_checks.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local DIR = "C:/hadron/traces/end_checks/"
local S2 = 0x021C40E0
local COMBAT = 0x021C9A3C
local COMBO_BEST = S2 + 0x39D4
local CLASS = 0x021C0100 + 0xA8

local CHECKS = {
  { name = "combo", combo = 260 },
  { name = "combo2", combo = 1234, our_hp = 999 },
  { name = "classe", class = 5 },
  { name = "illegale", illegal = true },
}

local out = assert(io.open(DIR .. "end_checks.log", "w"))
local current = nil
local written = false
local chef, chef_at = nil, nil

local function hex(v) return string.format("%08X", (v or 0) & 0xFFFFFFFF) end
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function bytes(addr, n)
  local t = {}
  for _, b in ipairs(memory.read_bytes_as_array(addr, n, BUS)) do t[#t + 1] = string.format("%02X", b) end
  return table.concat(t)
end
local function log(...) out:write(table.concat({ ... }, ";"), "\n"); out:flush() end

local function dump()
  log("I", emu.framecount(), current.name, bytes(u32(chef + 0xC), 0x80), bytes(u32(chef + 0x10), 0x28))
end

event.on_bus_exec(function()
  if chef ~= nil or current == nil then return end
  chef, chef_at = reg(0), emu.framecount()
  dump()
end, 0x0200C820, "ChecksChef")

-- Le drapeau des pièces illégales, juste avant sa lecture par le chef.
event.on_bus_exec(function()
  if current == nil or not current.illegal then return end
  local at = reg(13) + 0x7C
  log("X", emu.framecount(), current.name, "illégales", hex(u32(at)), "1")
  memory.write_u32_le(at, 1, BUS)
end, 0x0200C96C, "ChecksIllegal")

event.onframeend(function()
  if current == nil then return end
  if chef ~= nil and emu.framecount() == chef_at + 120 then dump() end
  if written or s32(COMBAT + 0x34) ~= 6 then return end
  written = true
  if current.combo then
    log("X", emu.framecount(), current.name, "combo", s32(COMBO_BEST), current.combo)
    memory.write_s32_le(COMBO_BEST, current.combo, BUS)
  end
  if current.class then
    log("X", emu.framecount(), current.name, "classe", s32(CLASS), current.class)
    memory.write_s32_le(CLASS, current.class, BUS)
  end
end)

PANEL_SCENES = {}
for _, c in ipairs(CHECKS) do
  PANEL_SCENES[#PANEL_SCENES + 1] = { name = c.name, foe_hp = 1, our_hp = c.our_hp, mute = true }
end
local index = 0
local load = savestate.load
pcall(function()
  savestate.load = function(...)
    index = index + 1
    current = CHECKS[index]
    written, chef, chef_at = false, nil, nil
    local r = load(...)
    log("#", "scène", current and current.name or "?")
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
PANEL_DIR = DIR
PANEL_SECONDS = 40
PANEL_FILM = "../end_checks/end_checks_film.log"
dofile("C:/hadron/tools/bizhawk-lua/end_panel.lua")
