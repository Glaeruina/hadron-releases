-- EXP-035 (Phase 8, sous-étape 5, palier 3) : les flottants simples du jeu. Chaque appel des
-- routines flottantes du programme principal, avec ses entrées et sa sortie, pendant des
-- lancements depuis le dé (vrai combat de vrai-combat-depart.State). ROM USA. Lancé par l'assistant.
--
-- Routines (début lu, EXP-035) :
--   0x020916E4 addition, 0x020936A0 soustraction, 0x020931B4 multiplication,
--   0x020926BC division ?, 0x02091C60 et 0x02091D10 comparaisons, 0x020930E8 entier → flottant,
--   0x02092E74 flottant → entier, 0x02092F70 flottant → entier non signé ?
--
-- Méthode : à l'entrée, on note (routine, r0, r1) sous l'adresse de retour lr ; un guet
-- d'exécution est posé sur chaque adresse de retour la première fois qu'on la voit ; quand elle
-- s'exécute, on écrit la ligne avec r0 (le résultat). Une pile par adresse de retour (appels
-- imbriqués ou répétés).
--
-- Scène : rien (comme cube_probe.lua), de Start jusqu'à 60 images après la sortie des deux
-- Robos. Lent : chaque adresse de retour vue reçoit un guet d'exécution (82 pour le vol des dés,
-- plus les 9 entrées), et BizHawk paie chaque guet à chaque instruction : 2 à 3 images par
-- seconde (premier essai, 2026-11-18, à cinq scènes : arrêté pendant la 2ᵉ ; la 1ʳᵉ, entière,
-- a suffi). Pour d'autres scènes, guetter moins d'adresses de retour à la fois.
--
-- Sortie : traces/float_trace.log
--   C;scène;image;routine;r0;r1;résultat;retour
--   #;scène;repère;image

local STATE = "C:/Emulators/BizHawk/NDS/State/vrai-combat-depart.State"
local OUT = "C:/hadron/traces/float_trace.log"
local BUS = "ARM9 System Bus"
local CUBES = 0x020EE770
local MATCH_START = 0x020E747C
local ROBO_SIZE_AT = 0x020E78B0
local MAX_FRAMES = 2600
local ROUTINES = {
  [0x020916E4] = "add", [0x020936A0] = "sub", [0x020931B4] = "mul", [0x020926BC] = "div",
  [0x02091C60] = "cmpA", [0x02091D10] = "cmpB", [0x020930E8] = "i2f", [0x02092E74] = "f2i",
  [0x02092F70] = "f2u",
}

local log = assert(io.open(OUT, "w"))
local scene_name = "?"
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function u16(a) return memory.read_u16_le(a, BUS) end
local function s8(a) return memory.read_s8(a, BUS) end

local pending = {}  -- adresse de retour → pile de { routine, r0, r1, image }
local watched = {}
local calls = 0

local function on_return(ret)
  return function()
    local stack = pending[ret]
    if not stack or #stack == 0 then return end
    local c = table.remove(stack)
    log:write(table.concat({ "C", scene_name, c[4], c[1], hex(c[2]), hex(c[3]), hex(reg(0)),
      hex(ret) }, ";"), "\n")
    calls = calls + 1
  end
end

for addr, name in pairs(ROUTINES) do
  event.on_bus_exec(function()
    -- En ARM, lr pointe sur l'instruction après le bl ; en Thumb (blx), le bit 0 vaut 1.
    local ret = reg(14) & 0xFFFFFFFE
    local stack = pending[ret]
    if not stack then
      stack = {}
      pending[ret] = stack
    end
    stack[#stack + 1] = { name, reg(0), reg(1), emu.framecount() }
    if not watched[ret] then
      watched[ret] = true
      event.on_bus_exec(on_return(ret), ret, "Ret" .. hex(ret))
    end
  end, addr, "Float" .. name)
end

local robos, M, pad_reads = {}, nil, 0
event.on_bus_exec(function()
  local base = reg(0)
  robos = { base, base + u32(ROBO_SIZE_AT) }
end, MATCH_START, "MatchStart")
event.on_bus_exec(function() M = reg(0) end, CUBES, "Cubes")
event.on_bus_exec(function() pad_reads = pad_reads + 1 end, 0x02027F30, "PadIn")

local function mark(name)
  log:write(table.concat({ "#", scene_name, name, emu.framecount() }, ";"), "\n")
end
local function aiming() return M ~= nil and s32(M + 0x454) == 4 end
local function fired() return M ~= nil and s32(M + 0x454) >= 5 end
local function flag(n) return robos[n] and s8(robos[n] + 2) or nil end

local function run(name, aim, a_intro, a_tick, hold_canon)
  scene_name = name
  robos, M, pad_reads, pending = {}, nil, 0, {}
  assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
  mark("départ")
  local frame = 0
  local function advance(keys)
    if keys then joypad.set(keys) end
    emu.frameadvance()
    frame = frame + 1
  end
  advance({ Start = true })
  advance({ Start = true })
  while pad_reads == 0 and frame < MAX_FRAMES do advance(nil) end
  local first = frame
  while not fired() and frame < MAX_FRAMES do
    local keys = {}
    if aim then keys[aim] = true end
    if a_intro and frame - first >= 10 and frame - first < 12 then keys.A = true end
    if a_tick and aiming() and u16(M + 0x44A) == a_tick then keys.A = true end
    if hold_canon and aiming() then keys.A = true end
    advance(keys)
  end
  mark("tir")
  local k, out_at = 0, nil
  while frame < MAX_FRAMES do
    if flag(1) == 3 and flag(2) == 3 and not out_at then
      out_at = frame
      mark("deux Robos sortis")
    end
    if out_at and frame - out_at >= 60 then break end
    if flag(1) == 2 then
      advance((k % 4) < 2 and { A = true } or nil)
      k = k + 1
    else
      advance(nil)
    end
  end
  mark("fin")
end

run("rien", nil, false, nil, false)
log:write(table.concat({ "#", "total", "appels", calls }, ";"), "\n")
log:close()
client.exit()
