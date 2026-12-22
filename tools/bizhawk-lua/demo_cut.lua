-- M6-c0, étape 3 : la démo coupée par A pendant ses premiers tours (training.rs, `demo_live`).
-- ROM USA. Lancé par l'assistant avec une configuration de BizHawk à part (--config).
--
-- Depuis l'allumage (la démo 1 commence vers l'image 1 303 ; un état gardé en mémoire à l'image
-- 1 200, rechargé pour chaque décalage ; titre-demo1.State, plus ancien, bloque le script) : un premier passage sans touche
-- repère l'image du premier tour du combat (0x020E6824, CombatLoopTop : r9 pointe sur la phase).
-- Puis, pour chaque décalage d (en images depuis ce premier tour), la sauvegarde rechargée, A
-- tenu une seule image à l'image « premier tour + d », et chaque tour noté jusqu'à la phase 0xC
-- (la démo coupée) et quelques tours après.
--
-- Sortie : traces/demo_cut/demo_cut.log
--   F;image du premier tour (depuis le chargement)
--   T;décalage;n° du tour (1 = le premier);image;phase

local BUS = "ARM9 System Bus"
local SAVE_AT = 1200
local state = nil
local OUT = "C:/hadron/traces/demo_cut/demo_cut.log"
local OFFSETS = { -40, -20, -10, -5, -3, -2, -1, 0, 1, 2, 3, 4, 5, 6, 600 }

local out = assert(io.open(OUT, "w"))
local function write(...)
  out:write(table.concat({ ... }, ";"), "\n")
  out:flush()
end

local frame, tours, last_phase = 0, 0, -1
event.on_bus_exec(function()
  tours = tours + 1
  last_phase = memory.read_s32_le(emu.getregister("ARM9 r9") & 0xFFFFFFFF, BUS)
  if CUT_OFFSET then
    write("T", CUT_OFFSET, tours, frame, last_phase)
  end
end, 0x020E6824, "DemoCutTour")

local function reset()
  memorysavestate.loadcorestate(state)
  frame, tours, last_phase = SAVE_AT, 0, -1
end

local function main()
-- Premier passage : l'image du premier tour, l'état gardé en chemin.
while frame < SAVE_AT do
  emu.frameadvance()
  frame = frame + 1
  if frame % 500 == 0 then write("#", frame, tours) end
end
assert(tours == 0, "le combat a commencé avant l'état gardé")
state = memorysavestate.savecorestate()
while tours == 0 and frame < 4000 do
  emu.frameadvance()
  frame = frame + 1
  if frame % 500 == 0 then write("#", frame, tours) end
end
assert(tours > 0, "aucun tour du combat")
local first = frame
write("F", first)

for _, d in ipairs(OFFSETS) do
  CUT_OFFSET = d
  reset()
  local cut_at = nil
  while frame < first + d + 80 or (cut_at == nil and frame < first + d + 200) do
    if frame == first + d - 1 then
      joypad.set({ A = true })
    end
    emu.frameadvance()
    frame = frame + 1
    if last_phase == 0xC and cut_at == nil then
      cut_at = tours
    end
    if cut_at and tours > cut_at + 3 then
      break
    end
  end
  CUT_OFFSET = nil
end
end
local ok, err = pcall(main)
if not ok then write("E", tostring(err)) end
out:close()
client.exit()
