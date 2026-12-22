-- Phase 9, sous-étapes 3 + 4 (EXP-044, relevé 2) : le fondu d'entrée du vrai combat, depuis le
-- noir. ROM USA. Lancé par l'assistant. Aucun appel externe : tout est lu par le bus de l'ARM9.
--
-- Image : au premier tour de l'intro, les deux écrans sont noirs, puis s'éclairent (relevé 1).
-- Depuis vrai-combat-depart.State, Start, et on note chaque appel du pas du fondu (0x020EC210 :
-- r0 = l'objet combat, fondu en + 0x0C (valeur), + 0x10 (pas), + 0x14 (cible), fx32) avec le tour en cours, et
-- MASTER_BRIGHT des deux écrans à la fin de chaque image.
--
-- Sortie : traces/fade_in.log
--   T;image;tour                         début d'un tour (0x020E6824, compteur [sp + 0x124])
--   F;image;objet;valeur;pas;cible       entrée de 0x020EC210 (décimal)
--   R;image;MB A;MB B                    fin d'image, quand ils changent (hex)
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/fade_in.lua" "C:/hadron/rom/cra-usa.nds"

local STATE = "C:/Emulators/BizHawk/NDS/State/vrai-combat-depart.State"
local BUS = "ARM9 System Bus"
local out = assert(io.open("C:/hadron/traces/fade_in.log", "w"))
local running = false
local last = nil
local function s32(a) return memory.read_s32_le(a, BUS) end

event.on_bus_exec(function()
  if not running then return end
  out:write("T;", emu.framecount(), ";", memory.read_u32_le(emu.getregister("ARM9 r13") + 0x124, BUS), "\n")
end, 0x020E6824, "FadeTurn")

event.on_bus_exec(function()
  if not running then return end
  local o = emu.getregister("ARM9 r0")
  out:write("F;", emu.framecount(), ";", string.format("%08X", o), ";", s32(o + 0x0C), ";",
    s32(o + 0x10), ";", s32(o + 0x14), "\n")
end, 0x020EC210, "FadeStep")

event.onframeend(function()
  if not running then return end
  local r = string.format("%04X;%04X", memory.read_u16_le(0x0400006C, BUS),
    memory.read_u16_le(0x0400106C, BUS))
  if r ~= last then
    out:write("R;", emu.framecount(), ";", r, "\n")
    last = r
  end
end, "FadeFrame")

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
running = true
for k = 1, 220 do
  joypad.set(k <= 2 and { Start = true } or {})
  emu.frameadvance()
end
running = false
out:close()
client.exit()
