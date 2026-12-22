-- Phase 9, sous-étape 4 (EXP-041, palier C, pas C2) : l'écran du bas pendant la scène de fin.
-- ROM USA. Lancé par l'assistant. Aucun appel externe : tout est lu par le bus de l'ARM9.
--
-- Image : pendant la scène de fin, l'écran du bas montre un fond (un logo) qui défile. Les
-- registres de défilement ne se relisent pas : on guette leurs écritures (deux guets) et on note
-- la valeur à chaque changement, avec l'instruction qui écrit. On note aussi, à chaque image, les
-- registres lisibles du moteur du bas, et on recopie une fois sa mémoire des fonds et sa palette.
--
-- end_film.lua sans ses captures (scènes parfaite et defaite), plus :
--   O;image;scène;adresse;valeur;pc     écriture du défilement de BG0 du bas (0x04001010 :
--                                       HOFS, 0x04001012 : VOFS ; 32 bits = les deux),
--                                       seulement quand la valeur change
--   R;image;scène;DISPCNT B;BG0CNT;BG1CNT;BG2CNT;BG3CNT;BLDCNT B;BLDALPHA B;MASTER_BRIGHT B
--                                       à la fin de chaque image, du verdict à verdict + LENGTH
--   K;image;scène;pas                   chaque pas de la scène de fin (guet de 0x0200D684)
--   V;image;scène;fichier               mémoire des fonds du bas (0x06200000, 128 Kio) et
--                                       palette du bas (0x05000400, 1 Kio : fonds puis sprites)
--                                       recopiées à verdict + DUMP_AT
--   S;image;fichier                     capture (deux écrans) : chaque image de verdict + 70 à
--                                       verdict + 130, puis toutes les 10 images
-- Sortie : traces/end_bottom/end_bottom.log, captures et copies dans traces/end_bottom/.
-- Le dossier traces/end_bottom/ doit exister.
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/end_bottom.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local DIR = "C:/hadron/traces/end_bottom/"
local LENGTH = 700
local DUMP_AT = 150

local out = assert(io.open(DIR .. "end_bottom.log", "w"))
local scene_name = "?"
local verdict_at = nil
local steps = 0
local last = {}

local function hex(v, n) return string.format("%0" .. (n or 4) .. "X", v & 0xFFFFFFFF) end
local function r16(addr) return hex(memory.read_u16_le(addr, BUS)) end

-- Le verdict rangé (0x020E8410, comme end_film.lua).
event.on_bus_exec(function()
  if verdict_at == nil then verdict_at = emu.framecount() end
end, 0x020E8410, "BottomVerdict")

event.on_bus_exec(function()
  steps = steps + 1
  out:write("K;", emu.framecount(), ";", scene_name, ";", steps, "\n")
end, 0x0200D684, "BottomStep")

for _, addr in ipairs({ 0x04001010, 0x04001012 }) do
  event.on_bus_write(function(_, value)
    if verdict_at == nil then return end
    local v = value or 0
    if last[addr] == v then return end
    last[addr] = v
    out:write("O;", emu.framecount(), ";", scene_name, ";", hex(addr, 8), ";", hex(v, 8), ";",
      hex(emu.getregister("ARM9 r15"), 8), "\n")
  end, addr, "BottomScroll" .. hex(addr, 8))
end

local function dump(path, addr, size)
  local f = assert(io.open(path, "wb"))
  local bytes = memory.read_bytes_as_array(addr, size, BUS)
  local chunk = {}
  for i = 1, #bytes do
    chunk[#chunk + 1] = string.char(bytes[i])
    if #chunk == 4096 then f:write(table.concat(chunk)); chunk = {} end
  end
  f:write(table.concat(chunk))
  f:close()
end

event.onframeend(function()
  if verdict_at == nil then return end
  local n = emu.framecount()
  local o = n - verdict_at
  if o > LENGTH then return end
  out:write("R;", n, ";", scene_name, ";", hex(memory.read_u32_le(0x04001000, BUS), 8), ";",
    r16(0x04001008), ";", r16(0x0400100A), ";", r16(0x0400100C), ";", r16(0x0400100E), ";",
    r16(0x04001050), ";", r16(0x04001052), ";", r16(0x0400106C), "\n")
  if o == DUMP_AT then
    local vram = DIR .. scene_name .. "_" .. n .. "_bg.bin"
    local pal = DIR .. scene_name .. "_" .. n .. "_pal.bin"
    dump(vram, 0x06200000, 0x20000)
    dump(pal, 0x05000400, 0x400)
    out:write("V;", n, ";", scene_name, ";", vram, ";", pal, "\n")
  end
  if (o >= 70 and o <= 130) or o % 10 == 0 then
    local file = DIR .. scene_name .. "_" .. n .. ".png"
    client.screenshot(file)
    out:write("S;", n, ";", file, "\n")
  end
end)

END_SCENES = {
  { name = "parfaite", foe_hp = 1, our_hp = nil, mute = true },
  { name = "defaite", foe_hp = nil, our_hp = 1, mute = false },
}
local index = 0
local load = savestate.load
pcall(function()
  savestate.load = function(...)
    index = index + 1
    scene_name = END_SCENES[index] and END_SCENES[index].name or "?"
    verdict_at, steps, last = nil, 0, {}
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
END_LOG = "../end_bottom/end_bottom_film.log"
dofile("C:/hadron/tools/bizhawk-lua/end_film.lua")
