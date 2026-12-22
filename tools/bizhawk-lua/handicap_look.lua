-- Phase 8, sous-étape 4 (EXP-033, relevé 2, repérage) : le handicap proposé par le jeu.
-- ROM USA. Lancé par l'assistant.
--
-- Sauvegarde : combat-handicap25.State (faite par le développeur le 2026-11-18, après trois
-- défaites de suite : le jeu propose un handicap de 25 % à l'adversaire, ou de continuer
-- sans handicap). On ne connaît ni l'écran exact ni le choix sélectionné : capture au
-- chargement, A (le choix par défaut), puis 1 500 images avec une capture toutes les 60.
--
-- Au coup d'envoi (0x020E747C) : la fiche de match entière, comme handicap_probe.lua, plus
-- l'adresse de retour (lr) et sp, pour remonter à la fonction qui la prépare.
--
-- Sortie : traces/handicap_look.log
--   B;image;lr;sp;r10;prep;prep+0x00..0xFC (64 mots)
--   X;image;PV robo 0;PV robo 1                 sortie de la fonction
--   #;repère;image
-- Captures : traces/handicap_look_<n>.png

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-handicap25.State"
local OUT = "C:/hadron/traces/handicap_look.log"
local SHOTS = "C:/hadron/traces/handicap_look_"
local BUS = "ARM9 System Bus"

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function i32(a) return memory.read_s32_le(a, BUS) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function valid(a)
  return (a >= 0x02000000 and a < 0x02400000) or (a >= 0x027E0000 and a < 0x027E4000)
end

local base = nil
event.on_bus_exec(function()
  base = reg(0)
  local prep = u32(base + 0x9420)
  local out = { "B", emu.framecount(), hex(reg(14)), hex(reg(13)), hex(base), hex(prep) }
  for k = 0, 63 do out[#out + 1] = valid(prep) and hex(u32(prep + 4 * k)) or "-" end
  log:write(table.concat(out, ";"), "\n")
end, 0x020E747C, "MatchStart")

event.on_bus_exec(function()
  if not base then return end
  local size = u32(0x020E78B0)
  log:write(table.concat({ "X", emu.framecount(), i32(base + 0x34), i32(base + size + 0x34) },
    ";"), "\n")
end, 0x020E78A0, "MatchStartEnd")

local shots = 0
local function shot()
  shots = shots + 1
  client.screenshot(SHOTS .. shots .. ".png")
end
local function mark(name) log:write("#;", name, ";", emu.framecount(), "\n") end

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
mark("départ")
emu.frameadvance()
shot()
for _ = 1, 30 do emu.frameadvance() end
shot()
mark("A")
for _ = 1, 2 do joypad.set({ A = true }); emu.frameadvance() end
for f = 1, 1500 do
  emu.frameadvance()
  if f % 60 == 0 then shot() end
end
mark("fin")
log:close()
client.exit()
