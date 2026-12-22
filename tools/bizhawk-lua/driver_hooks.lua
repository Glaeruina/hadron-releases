-- Phase 9, sous-étape 6 (audio), EXP-057, palier 3, pas 3c : les guets sur le pilote son de
-- l'ARM7, partagés par les films qui veulent relever le séquenceur. ROM USA.
--
-- Image : une caméra posée au-dessus du musicien. À chaque tour de son fil, on photographie
-- ses pupitres, ses pistes et ses doigts (la mémoire du pilote), puis on note ce qu'il écrit
-- dans les registres des canaux. Lecture seule : guets d'exécution seulement.
-- Structures et adresses : docs/re/systems/sound-driver.md. Guets posés dans la zone de l'ARM9
-- (la seule que melonDS accepte ; ils se déclenchent pour l'ARM7, EXP-057 palier 0) ; la
-- mémoire de l'ARM7 se lit par « ARM7 WRAM » (sonde driver_sonde.lua, 2026-11-23).
--
-- Emploi, depuis un film :
--   dofile("C:/hadron/tools/bizhawk-lua/driver_hooks.lua")
--   driver_hooks(write, bios_path)
-- write(champs) : écrit une ligne (le film y ajoute scène et image) ; bios_path : fichier où
-- copier une fois la zone « ARM7 BIOS » (tables de volume et de hauteur, H-065), ou nil.
--
-- Lignes (champs après ce que le film ajoute ; t = rang du tour du fil du son, depuis 1) :
--   aU;t;cycles                    entrée de SND_UpdateExChannelArm7 (0x03800604), début du
--                                  tour ; cycles = emu.totalexecutedcycles()
--   aD;t;quoi;n;octets             ce qui a changé depuis le dernier aD du même objet, lu à
--                                  l'entrée du tour (état laissé par le tour précédent) :
--                                  C canal n (0x54 octets), P lecteur n (0x24), K piste n
--                                  (0x40), W zone partagée (n = 0, 0x2A0 octets), R graine (4)
--   aE;t;cnt0;…;cnt15;cycles       SOUNDxCNT des 16 canaux à la sortie de la mise à jour des
--                                  registres (0x038007E0), bit 31 de départ compris ; cycles :
--                                  juste après les bits de départ (palier 4)
--   aP;t;cycles                    entrée de SND_CommandProcArm7 (0x03802E6C) : l'instant où le
--                                  pilote lit les commandes de l'ARM9 (pas 3f2)
--   aM;t;tic                       entrée de SND_SeqMainArm7 : 1 = tic, 0 = réveil sans tic
--   aK;t;cycles;masque             le masque des lecteurs qui jouent, juste écrit dans la zone
--                                  partagée (0x038024A8, fin de SND_SeqMainArm7 ; pas 3f3)
--   aN;t;lecteur;piste;note;vélocité;durée   SND_SeqTrackNoteOnArm7 (piste : rang 0..31)
--   aW;t;S;canal;source;format;répétition;début de boucle;longueur;volume;décalage;minuteur;pan
--                                  SND_SetupChannelPcmArm7 (départ d'un échantillon)
--   aW;t;T;canal;minuteur          SND_SetChannelTimerArm7
--   aW;t;V;canal;volume;décalage   SND_SetChannelVolumeArm7
--   aW;t;A;canal;pan               SND_SetChannelPanArm7
--   aW;t;X;canal;maintien          SND_StopChannelArm7
--                                  (chaque ligne aW finit par les cycles de l'écriture, palier 4)
--                                  (outil C# : puis le BlipTimer de melonDS, palier 4b)
--   aS;t;lecteur;données;décalage;banque   SND_PrepareSeqArm7 (une séquence préparée)
--   aG;t;lecteur                   SND_StartPreparedSeqArm7 (lancée)
--   aX;t;lecteur                   SND_StopSeqArm7
-- Nombres en hexadécimal, sauf t et cycles.

local DRIVER_BUS = "ARM9 System Bus"
local ARM7_RAM, ARM7_BUS = "ARM7 WRAM", "ARM7 System Bus"
local DRIVER_BASE = 0x03808C04 -- canaux (16 × 0x54), puis lecteurs (16 × 0x24), puis pistes (32 × 0x40)
local DRIVER_SIZE = 16 * 0x54 + 16 * 0x24 + 32 * 0x40
local SHARED_PTR, SEED, TRACKS = 0x03808C00, 0x038082F8, 0x03809384

local HEX = {}
for b = 0, 255 do HEX[b] = string.format("%02X", b) end

function driver_hooks(write, bios_path)
  local function reg(n) return emu.getregister("ARM7 r" .. n) end
  local function hex(v) return string.format("%X", v & 0xFFFFFFFF) end
  local function ram(addr, size) return memory.read_bytes_as_array(addr - 0x03800000, size, ARM7_RAM) end
  local function stack(k) return memory.read_u32_le(reg(13) + 4 * k, ARM7_BUS) end
  local turn = 0
  local last = {}
  local function cycles()
    local ok, value = pcall(emu.totalexecutedcycles)
    return ok and tostring(value) or "-"
  end
  -- Une écriture de registre, datée (palier 4 : le mélangeur la place entre deux mélanges).
  local function stamped(fields)
    fields[#fields + 1] = cycles()
    write(fields)
  end

  local function slice(bytes, from, size)
    local parts = {}
    for i = from + 1, from + size do parts[#parts + 1] = HEX[bytes[i]] end
    return table.concat(parts)
  end
  local function changed(kind, n, text)
    local key = kind .. n
    if last[key] ~= text then
      last[key] = text
      write({ "aD", turn, kind, n, text })
    end
  end

  if bios_path then
    local out = assert(io.open(bios_path, "wb"))
    local bytes = memory.read_bytes_as_array(0, 0x4000, "ARM7 BIOS")
    local chars = {}
    for i, b in ipairs(bytes) do chars[i] = string.char(b) end
    out:write(table.concat(chars))
    out:close()
  end

  event.on_bus_exec(function()
    turn = turn + 1
    local ok, cycles = pcall(emu.totalexecutedcycles)
    write({ "aU", turn, ok and tostring(cycles) or "-" })
    local bytes = ram(DRIVER_BASE, DRIVER_SIZE)
    for n = 0, 15 do changed("C", n, slice(bytes, n * 0x54, 0x54)) end
    for n = 0, 15 do changed("P", n, slice(bytes, 16 * 0x54 + n * 0x24, 0x24)) end
    for n = 0, 31 do changed("K", n, slice(bytes, 16 * 0x54 + 16 * 0x24 + n * 0x40, 0x40)) end
    local shared = memory.read_u32_le(SHARED_PTR - 0x03800000, ARM7_RAM)
    if shared ~= 0 then
      changed("W", 0, slice(memory.read_bytes_as_array(shared, 0x2A0, ARM7_BUS), 0, 0x2A0))
    end
    changed("R", 0, slice(ram(SEED, 4), 0, 4))
  end, 0x03800604, "drv_update", DRIVER_BUS)

  event.on_bus_exec(function()
    local cnt = { "aE", turn }
    for n = 0, 15 do cnt[#cnt + 1] = hex(memory.read_u32_le(0x04000400 + 0x10 * n, ARM7_BUS)) end
    stamped(cnt)
  end, 0x038007E0, "drv_update_end", DRIVER_BUS)

  event.on_bus_exec(function()
    local ok, cycles = pcall(emu.totalexecutedcycles)
    write({ "aP", turn, ok and tostring(cycles) or "-" })
  end, 0x03802E6C, "drv_command_proc", DRIVER_BUS)

  event.on_bus_exec(function()
    local ok, cycles = pcall(emu.totalexecutedcycles)
    write({ "aK", turn, ok and tostring(cycles) or "-", hex(reg(5) & 0xFFFF) })
  end, 0x038024A8, "drv_status_written", DRIVER_BUS)

  event.on_bus_exec(function()
    write({ "aM", turn, reg(0) })
  end, 0x03802418, "drv_seq_main", DRIVER_BUS)

  event.on_bus_exec(function()
    write({ "aN", turn, hex((reg(1) - 0x03809144) // 0x24), hex((reg(0) - TRACKS) // 0x40),
      hex(reg(2)), hex(reg(3)), hex(stack(0)) })
  end, 0x038013A4, "drv_note_on", DRIVER_BUS)

  event.on_bus_exec(function()
    stamped({ "aW", turn, "S", hex(reg(0)), hex(reg(1)), hex(reg(2)), hex(reg(3)),
      hex(stack(0)), hex(stack(1)), hex(stack(2)), hex(stack(3)), hex(stack(4)), hex(stack(5)) })
  end, 0x037FF398, "drv_setup_pcm", DRIVER_BUS)
  event.on_bus_exec(function()
    stamped({ "aW", turn, "T", hex(reg(0)), hex(reg(1) & 0xFFFF) })
  end, 0x037FF168, "drv_timer", DRIVER_BUS)
  event.on_bus_exec(function()
    stamped({ "aW", turn, "V", hex(reg(0)), hex(reg(1)), hex(reg(2)) })
  end, 0x037FF180, "drv_volume", DRIVER_BUS)
  event.on_bus_exec(function()
    stamped({ "aW", turn, "A", hex(reg(0)), hex(reg(1)) })
  end, 0x037FF0EC, "drv_pan", DRIVER_BUS)
  event.on_bus_exec(function()
    stamped({ "aW", turn, "X", hex(reg(0)), hex(reg(1)) })
  end, 0x037FF204, "drv_stop", DRIVER_BUS)

  event.on_bus_exec(function()
    write({ "aS", turn, hex(reg(0)), hex(reg(1)), hex(reg(2)), hex(reg(3)) })
  end, 0x038022C4, "drv_prepare", DRIVER_BUS)
  event.on_bus_exec(function()
    write({ "aG", turn, hex(reg(0)) })
  end, 0x038022A4, "drv_start", DRIVER_BUS)
  event.on_bus_exec(function()
    write({ "aX", turn, hex(reg(0)) })
  end, 0x0380222C, "drv_stop_seq", DRIVER_BUS)
end
