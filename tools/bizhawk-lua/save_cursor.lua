-- Phase 11, étape 11.3, Save, partie d4 (EXP-067) : le curseur du texte pendant l'écriture.
-- ROM USA. Lancé par l'assistant, la sauvegarde du développeur mise à l'abri (README, point 12).
--
-- Image : on regarde la petite horloge du curseur (son lecteur d'animation) à chaque fois que
-- quelqu'un la fait avancer, pour savoir qui l'avance et de combien pendant les tours lents de
-- l'écriture.
--
-- Sortie (<HADRON_OUT>, dossier existant) : save_cursor.log
--   #;départ;image de l'émulateur
--   T;image du film                                  début d'un tour de la carte
--   A;image du film;pas (r1);lr;page avant;temps avant  chaque AnimCellStep sur le lecteur du
--                                                    curseur (TextSys courant 0x020DD278 + 0x38)
-- Les touches : screens.lua (HADRON_KEYS, HADRON_FRAMES ; HADRON_EVERY=0 : aucune capture).

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local base = emu.framecount()
local log = assert(io.open(DIR .. "save_cursor.log", "w"))
log:write("#;départ;", base, "\n")
local function u32(a) return memory.read_u32_le(a, BUS) end

event.on_bus_exec(function()
  log:write("T;", emu.framecount() - base, "\n")
end, 0x02137604, "SaveCursorTour")

event.on_bus_exec(function()
  local sys = u32(0x020DD278)
  if sys < 0x02000000 or sys >= 0x02400000 then return end
  local anim = u32(sys + 0x38)
  if emu.getregister("ARM9 r0") ~= anim then return end
  local seq = u32(anim + 0x18)
  local page = seq ~= 0 and (u32(anim) - u32(seq + 0x0C)) // 8 or -1
  log:write(table.concat({ "A", emu.framecount() - base, emu.getregister("ARM9 r1"),
    string.format("%08X", emu.getregister("ARM9 r14")), page, u32(anim + 0x0C) }, ";"), "\n")
end, 0x0209E940, "SaveCursorStep")

local exit = client.exit
client.exit = function() log:close() exit() end
dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
