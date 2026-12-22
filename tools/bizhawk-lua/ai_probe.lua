-- Phase 10, sous-étape 10.1 (EXP-060) : la sonde de l'IA. L'IA de l'adversaire passe-t-elle
-- seulement par une manette virtuelle, ou écrit-elle aussi l'état des Robos ? ROM USA. Lancé
-- par l'assistant.
--
-- Deux scènes depuis vrai-combat-depart.State (stage001 contre TF_01, profil cmd002, départ
-- du cube) : Start à l'image 10, puis A martelé 2/2 (notre lancement, puis des sauts) :
--   normal : rien n'est changé ;
--   zero   : les boutons et le toucher rendus par l'IA sont remplacés par 0 (r0 au retour
--            d'AiGetPadButtons et d'AiGetTouchRequest, dans CombatMain) ;
--   zero_calme : comme zero, et nous ne touchons plus à rien une fois le combat commencé
--            (phase 5) : témoin sans poussée de notre Robo.
--
-- Sortie : traces/ai_probe.log (hexadécimal, sauf mention)
--   T;scène;image;tour (décimal);phase (décimal)          début du tour (PhaseSwitch)
--   S;scène;image;générateur avant;générateur après        autour d'AiBrainsStep
--   W;scène;image;robo (1 = nous, 2 = l'adversaire);décalage;avant;après
--                     un mot d'un Robo changé pendant AiBrainsStep (photo avant / après)
--   B;scène;image;boutons rendus par l'IA (avant remplacement)
--   H;scène;image;toucher rendu par l'IA (avant remplacement)
--   U;scène;image;robo;appuyés;relâchés;tenus;toucher;x;y;z (décimal)   entrée d'UpdateRobo
--   #;scène;repère;image

local STATE = "C:/Emulators/BizHawk/NDS/State/vrai-combat-depart.State"
local OUT = "C:/hadron/traces/ai_probe.log"
local BUS = "ARM9 System Bus"
local MATCH_START, ROBO_SIZE_AT = 0x020E747C, 0x020E78B0
local SWITCH, UPDATE_ROBO = 0x020E6824, 0x020F5050
local BRAINS, BRAINS_RET = 0x02109618, 0x020E6674 -- AiBrainsStep, et l'instruction après son appel
local PAD_RET, TOUCH_RET = 0x020E67BC, 0x020E67D4 -- après AiGetPadButtons, après AiGetTouchRequest
local RAND = 0x020C85B0
local FRAMES = 2400

local log = assert(io.open(OUT, "w"))
local scene = "?"
local function write(tag, ...)
  log:write(table.concat({ tag, scene, emu.framecount(), ... }, ";"), "\n")
end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function u16(a) return memory.read_u16_le(a, BUS) end

local robos, size = {}, 0
local phase = -1
event.on_bus_exec(function()
  local base = reg(0)
  size = u32(ROBO_SIZE_AT)
  robos = { base, base + size } -- notre Robo d'abord (adresse la plus basse)
end, MATCH_START, "MatchStart")

event.on_bus_exec(function()
  phase = s32(reg(9))
  write("T", u32(reg(13) + 0x124), phase)
end, SWITCH, "PhaseSwitch")

-- Photo des deux Robos à l'entrée d'AiBrainsStep, comparée mot à mot au retour.
local before, rand_before = nil, nil
event.on_bus_exec(function()
  rand_before = u32(RAND)
  if #robos ~= 2 then return end
  before = { memory.read_bytes_as_array(robos[1], size, BUS),
             memory.read_bytes_as_array(robos[2], size, BUS) }
end, BRAINS, "AiBrainsStep")

event.on_bus_exec(function()
  if rand_before == nil then return end
  write("S", hex(rand_before), hex(u32(RAND)))
  rand_before = nil
  if before == nil then return end
  for n = 1, 2 do
    local a, b = before[n], memory.read_bytes_as_array(robos[n], size, BUS)
    for i = 1, size - 3, 4 do
      if a[i] ~= b[i] or a[i + 1] ~= b[i + 1] or a[i + 2] ~= b[i + 2] or a[i + 3] ~= b[i + 3] then
        local va = a[i] | (a[i + 1] << 8) | (a[i + 2] << 16) | (a[i + 3] << 24)
        local vb = b[i] | (b[i + 1] << 8) | (b[i + 2] << 16) | (b[i + 3] << 24)
        write("W", n, string.format("%04X", i - 1), hex(va), hex(vb))
      end
    end
  end
  before = nil
end, BRAINS_RET, "AiBrainsStepRet")

event.on_bus_exec(function()
  write("B", hex(reg(0)))
  if scene ~= "normal" then emu.setregister("ARM9 r0", 0) end
end, PAD_RET, "AiPadRet")

event.on_bus_exec(function()
  write("H", hex(reg(0)))
  if scene ~= "normal" then emu.setregister("ARM9 r0", 0) end
end, TOUCH_RET, "AiTouchRet")

event.on_bus_exec(function()
  local s = reg(0)
  local n = (s == robos[1] and 1) or (s == robos[2] and 2) or nil
  if n == nil then return end
  write("U", n, hex(u16(s + 0x3ABC)), hex(u16(s + 0x3ABE)), hex(u16(s + 0x3AC0)), hex(u32(s + 0x3AC4)),
    s32(s + 0x70), s32(s + 0x74), s32(s + 0x78))
end, UPDATE_ROBO, "UpdateRobo")

local function mark(name) log:write("#;", scene, ";", name, ";", emu.framecount(), "\n") end

local function run(name)
  scene, robos, before, rand_before, phase = name, {}, nil, nil, -1
  assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
  mark("départ")
  for i = 1, FRAMES do
    local keys = {}
    if i == 10 or i == 11 then keys.Start = true
    elseif i > 40 and i % 4 < 2 and not (name == "zero_calme" and phase == 5) then keys.A = true end
    joypad.set(keys)
    emu.frameadvance()
  end
  mark("fin")
end

pcall(client.speedmode, 6400)
run("normal")
run("zero")
run("zero_calme")
pcall(client.speedmode, 100)
log:close()
client.exit()
