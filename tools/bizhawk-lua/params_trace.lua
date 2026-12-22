-- Phase 5, sous-étape 2 (EXP-017, relevé 19) : d'où viennent les réglages de déplacement
-- de notre Robo ? Ils vivent dans S + 0x39F0..0x3AC0 (H-033). On guette chaque écriture dans
-- cette zone pendant la création du Robo, avec l'instruction qui écrit et ses registres.
-- Sans personne devant. ROM USA.
--
-- Départ : combat-depart.State (menu du garage) ; R ouvre l'arène de test. Dans cette
-- arène, notre Robo est toujours en S = 0x021C0248 (relevés 15 à 17 ; BizHawk est
-- déterministe) : les guets peuvent être posés avant sa création.
--
-- Sortie : traces/params_trace.log (hexadécimal) :
--   W;image;décalage;valeur;r15;r14;r0..r12     une écriture dans la zone (décalage depuis S)
--   F;décalage;mot                               la zone entière, 600 images après R
--
-- Lancement (par l'assistant) :
--   EmuHawk.exe --fullscreen --lua=...\params_trace.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/params_trace.log"
local BUS = "ARM9 System Bus"
local S = 0x021C0248
-- La zone guettée, plus quelques champs lus par la marche (S + 0x3C, 0x40, 0x44, 0x64).
local FIRST, LAST = 0x39F0, 0x3AC0
local EXTRA = { 0x3C, 0x40, 0x44, 0x64 }

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", (v or 0) & 0xFFFFFFFF) end

local function watch(offset)
  event.on_bus_write(function(_, value)
    local regs = {}
    for i = 0, 12 do regs[#regs + 1] = hex(reg(i)) end
    log:write(table.concat({ "W", emu.framecount(), string.format("%04X", offset), hex(value),
      hex(reg(15)), hex(reg(14)), table.concat(regs, ";") }, ";"), "\n")
  end, S + offset, "P" .. offset)
end
-- Tous les 2 octets : une écriture de 16 bits ne déclenche que le guet de sa propre adresse.
for offset = FIRST, LAST, 2 do watch(offset) end
for _, offset in ipairs(EXTRA) do watch(offset) end

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
joypad.set({ R = true })
emu.frameadvance()
joypad.set({ R = true })
emu.frameadvance()
for _ = 1, 600 do emu.frameadvance() end

for offset = FIRST, LAST, 4 do
  log:write("F;", string.format("%04X", offset), ";", hex(memory.read_u32_le(S + offset, BUS)), "\n")
end
for _, offset in ipairs(EXTRA) do
  log:write("F;", string.format("%04X", offset), ";", hex(memory.read_u32_le(S + offset, BUS)), "\n")
end
log:close()
client.exit()
