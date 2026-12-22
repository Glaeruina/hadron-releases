-- Phase 9, sous-étape 6 (audio), EXP-057, palier 3, pas 3c, sonde : la mémoire du pilote son de
-- l'ARM7 se lit-elle, et par quelle zone ? ROM USA. Lancé par l'assistant.
--
-- Depuis le garage (combat-depart.State), R (arène de test), 300 images. À l'entrée de
-- SND_UpdateExChannelArm7 (0x03800604, début d'un tour du fil du son ; guet posé dans la zone
-- de l'ARM9, la seule que melonDS accepte, EXP-057 palier 0), on lit les 16 octets de tête du
-- canal 0 (0x03808C04) et le pointeur de la zone partagée (0x03808C00) par trois chemins :
-- « ARM7 System Bus », « ARM7 WRAM » (décalage depuis 0x03800000) et « ARM9 System Bus » (témoin :
-- l'ARM9 voit autre chose à ces adresses). On note aussi si emu.totalexecutedcycles existe, la
-- taille de la zone « ARM7 BIOS », et l'adresse de la zone partagée lue par l'ARM9.
--
-- Sortie : traces/audio/driver_sonde.log
--   Z;zone;taille                         les zones mémoire de melonDS
--   U;rang;image;cycles;bus7;wram7;bus9   les 30 premiers tours, puis un sur 50
--   #;…                                   repères

local DIR = "C:/hadron/traces/audio/"
local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local CHANNELS, SHARED = 0x03808C04, 0x03808C00

local log = assert(io.open(DIR .. "driver_sonde.log", "w"))
local function write(text)
  log:write(text, "\n")
  log:flush()
end

local function read(addr, size, zone)
  local ok, bytes = pcall(memory.read_bytes_as_array, addr, size, zone)
  if not ok then return "erreur " .. tostring(bytes) end
  local parts = {}
  for _, b in ipairs(bytes) do parts[#parts + 1] = string.format("%02X", b) end
  return table.concat(parts)
end

local function cycles()
  local ok, value = pcall(emu.totalexecutedcycles)
  if ok then return tostring(value) end
  return "-"
end

local turns = 0
local function run()
  for _, zone in ipairs(memory.getmemorydomainlist()) do
    write(string.format("Z;%s;%d", zone, memory.getmemorydomainsize(zone)))
  end
  assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
  event.on_bus_exec(function()
    turns = turns + 1
    if turns > 30 and turns % 50 ~= 0 then return end
    write(table.concat({
      "U", turns, emu.framecount(), cycles(),
      read(SHARED, 20, "ARM7 System Bus"),
      read(SHARED - 0x03800000, 20, "ARM7 WRAM"),
      read(SHARED, 20, "ARM9 System Bus"),
    }, ";"))
  end, 0x03800604, "driver_sonde", "ARM9 System Bus")
  write("#;R;image=" .. emu.framecount())
  for _ = 1, 2 do
    joypad.set({ R = true })
    emu.frameadvance()
  end
  for _ = 1, 300 do emu.frameadvance() end
  write("#;fin;tours=" .. turns)
end

local ok, err = pcall(run)
if not ok then write("ERREUR;" .. tostring(err)) end
log:close()
client.exit()
