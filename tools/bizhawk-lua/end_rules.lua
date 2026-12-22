-- Phase 9, sous-étape 4 (EXP-041, palier C, pas C3c) : les règles du panneau des résultats
-- (rangs HP, TIME, COMBO, argent, expérience). ROM USA. Lancé par l'assistant. Aucun appel externe.
--
-- Image : on joue trois victoires différentes, puis on photographie les deux fiches où le jeu
-- a rangé le combat (`info` : PV sur 1 000, durée, meilleur combo…) et ses résultats (`R` :
-- rangs, argent, expérience). Pendant le combat, on suit la pendule et le combo de
-- l'adversaire, pour savoir quand la pendule avance et ce que vaut le combo.
--
-- end_film.lua sans captures, scènes :
--   parfaite : l'adversaire à 1 PV, nous intacts (référence : $6.50, 21) ;
--   lente    : l'adversaire à 1 PV, nos PV à 650, 60 s sans tirer (rang TIME plus bas) ;
--   combo    : l'adversaire à 600 PV, nos rafales jusqu'au KO (un vrai combo).
-- Sortie : traces/end_rules/end_rules.log (le dossier doit exister), champs séparés par « ; » :
--   #;scène;nom;image   (et le journal d'end_film : F, W, H, A…)
--   C;image;scène;phase;pendule;combo de l'adversaire (meilleur, +0x04 ; total, +0x24)
--                                      à chaque changement, pendant le combat
--   O;image;scène;objet r9             entrée du chef de la scène de fin (0x0200C820)
--   I;image;scène;info (0x80 octets) ;R (0x28 octets)   en hexa, à l'entrée du chef puis
--                                      120 images plus tard
--   G;image;scène;r0;r1;r2;r3;[sp];[sp+4]   entrée du calcul des résultats (0x020253C8)
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" --fullscreen "--lua=C:/hadron/tools/bizhawk-lua/end_rules.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local DIR = "C:/hadron/traces/end_rules/"
local S2 = 0x021C40E0
local COMBAT = 0x021C9A3C
local COMBO = 0x39D4 -- objet combo de l'adversaire dans son Robo

local out = assert(io.open(DIR .. "end_rules.log", "w"))
local scene_name = "?"
local chef = nil
local chef_at = nil
local last = nil

local function hex(v) return string.format("%08X", (v or 0) & 0xFFFFFFFF) end
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function bytes(addr, n)
  local t = {}
  for _, b in ipairs(memory.read_bytes_as_array(addr, n, BUS)) do t[#t + 1] = string.format("%02X", b) end
  return table.concat(t)
end

local function dump()
  local info, r = u32(chef + 0xC), u32(chef + 0x10)
  out:write("I;", emu.framecount(), ";", scene_name, ";", bytes(info, 0x80), ";", bytes(r, 0x28), "\n")
end

event.on_bus_exec(function()
  if chef ~= nil then return end
  chef = reg(0)
  chef_at = emu.framecount()
  out:write("O;", chef_at, ";", scene_name, ";", hex(chef), "\n")
  dump()
end, 0x0200C820, "RulesChef")

event.on_bus_exec(function()
  local sp = reg(13)
  out:write("G;", emu.framecount(), ";", scene_name, ";", hex(reg(0)), ";", hex(reg(1)), ";",
    hex(reg(2)), ";", hex(reg(3)), ";", hex(u32(sp)), ";", hex(u32(sp + 4)), "\n")
end, 0x020253C8, "RulesCompute")

event.onframeend(function()
  if chef ~= nil then
    if emu.framecount() == chef_at + 120 then dump() end
    return
  end
  local clock_obj = u32(COMBAT + 0x9838)
  local clock = (clock_obj >= 0x02000000 and clock_obj < 0x02400000) and s32(clock_obj + 0x7C) or -1
  local line = table.concat({ s32(COMBAT + 0x34), clock, s32(S2 + COMBO + 0x04), s32(S2 + COMBO + 0x24) }, ";")
  if line ~= last then
    out:write("C;", emu.framecount(), ";", scene_name, ";", line, "\n")
    last = line
  end
end)

END_SCENES = {
  { name = "parfaite", foe_hp = 1, our_hp = nil, mute = true },
  { name = "lente", foe_hp = 1, our_hp = 650, mute = true, wait = 3600 },
  { name = "combo", foe_hp = 600, our_hp = nil, mute = true },
}
local index = 0
local load = savestate.load
pcall(function()
  savestate.load = function(...)
    index = index + 1
    scene_name = END_SCENES[index] and END_SCENES[index].name or "?"
    chef, chef_at, last = nil, nil, nil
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
END_SHOTS = false
END_SECONDS = 12
END_LOG = "../end_rules/end_rules_film.log"
dofile("C:/hadron/tools/bizhawk-lua/end_film.lua")
