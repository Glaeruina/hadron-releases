-- Phase 5, sous-étape 2 (EXP-017, relevé 19, test par modification) : on remplace en RAM les
-- jambes de notre Robo par une autre fiche juste avant que le jeu calcule ses réglages
-- (0x020F9FE4), puis on relève les réglages obtenus et un saut A tenu. Sans personne devant.
--
-- La fiche de remplacement est lue dans notre extraction locale (jamais versionnée).
--
-- Sortie : traces/params_mod.log (hexadécimal pour F, décimal pour J) :
--   M;image;adresse des jambes;adresse du corps    le remplacement
--   F;décalage;mot                                 S + 0x39F0..0x3AC0 après le calcul
--   J;image;y;vy;s8 S+4                            chaque pas pendant le saut
--
-- Lancement (par l'assistant) :
--   EmuHawk.exe --fullscreen --lua=...\params_mod.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = OUT_OVERRIDE or "C:/hadron/traces/params_mod.log"
local LEG = LEG_OVERRIDE or "C:/hadron/extracted/ndstool/data/perform/leg/leg017.bin"
local BUS = "ARM9 System Bus"
local S = 0x021C0248

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", (v or 0) & 0xFFFFFFFF) end
local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end

local f = assert(io.open(LEG, "rb"))
local leg = f:read("*a")
f:close()

-- À l'entrée du calcul : r0 = corps, r1 = jambes, r2 = destination (S + 0x39F8).
local replaced = false
event.on_bus_exec(function()
  if replaced or reg(2) ~= S + 0x39F8 then return end
  local dest = reg(1)
  for i = 1, #leg do memory.write_u8(dest + i - 1, leg:byte(i), BUS) end
  log:write("M;", emu.framecount(), ";", hex(dest), ";", hex(reg(0)), "\n")
  replaced = true
end, 0x020F9FE4, "SwapLegs")

local jumping = false
event.on_bus_exec(function()
  if not jumping then return end
  log:write(table.concat({ "J", emu.framecount(), s32(memory.read_u32_le(S + 0x74, BUS)),
    s32(memory.read_u32_le(S + 0x80, BUS)), memory.read_s8(S + 4, BUS) }, ";"), "\n")
end, 0x020E9638, "Step")

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
joypad.set({ R = true })
emu.frameadvance()
joypad.set({ R = true })
emu.frameadvance()
for _ = 1, 600 do emu.frameadvance() end
for offset = 0x39F0, 0x3AC0, 4 do
  log:write("F;", string.format("%04X", offset), ";", hex(memory.read_u32_le(S + offset, BUS)), "\n")
end
-- Un saut A tenu 30 images (bien plus que les poussées possibles), puis l'atterrissage.
jumping = true
for _ = 1, 30 do
  joypad.set({ A = true })
  emu.frameadvance()
end
for _ = 1, 90 do emu.frameadvance() end
log:close()
client.exit()
