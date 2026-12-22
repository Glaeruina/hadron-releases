-- Phase 5, sous-étape 4 (palier 4, H-036) : la hauteur du bassin au dessin. À 0x020F4DB8,
-- le jeu vient de calculer y_animé × (bassin au repos) / 5,1875 ; on relève les deux, le
-- drapeau [S + 0x50] et le sous-état S + 4, pour les deux Robos. Sans personne devant.
--
-- Départ : combat-depart.State (garage) ; R ouvre l'arène de test. Rien, marche, saut.
--
-- Sortie : traces/root_trace.log :
--   B;image;S;[S+0x50];s8 S+4;y animé (r4);y remis à l'échelle (r0)     (si le drapeau 4 est levé)
--   F;image;S;[S+0x50];s8 S+4;y animé                                     (entrée, à 0x020F4D80)
--
-- Lancement (par l'assistant) :
--   EmuHawk.exe --fullscreen --lua=...\root_trace.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/root_trace.log"
local BUS = "ARM9 System Bus"

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end

event.on_bus_exec(function()
  local s = reg(6)
  log:write(table.concat({ "F", emu.framecount(), string.format("%08X", s),
    string.format("%X", memory.read_u32_le(s + 0x50, BUS)), memory.read_s8(s + 4, BUS),
    s32(memory.read_u32_le(reg(13) + 8, BUS)) }, ";"), "\n")
end, 0x020F4D80, "RootIn")
event.on_bus_exec(function()
  local s = reg(6)
  log:write(table.concat({ "B", emu.framecount(), string.format("%08X", s),
    string.format("%X", memory.read_u32_le(s + 0x50, BUS)), memory.read_s8(s + 4, BUS),
    s32(reg(4)), s32(reg(0)) }, ";"), "\n")
end, 0x020F4DB8, "RootScaled")

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
joypad.set({ R = true })
emu.frameadvance()
joypad.set({ R = true })
emu.frameadvance()
for _ = 1, 600 do emu.frameadvance() end
for _ = 1, 40 do
  joypad.set({ Right = true })
  emu.frameadvance()
end
for _ = 1, 10 do
  joypad.set({ A = true })
  emu.frameadvance()
end
for _ = 1, 60 do emu.frameadvance() end
log:close()
client.exit()
