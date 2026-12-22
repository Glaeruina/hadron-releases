-- Phase 8, sous-étape 5, palier 4, pas 4a (EXP-034, relevé 6) : le Robo dans son dé, des phases
-- 1 à 5. ROM USA. Lancé par l'assistant.
--
-- Lu dans le code : le pas du combat (0x020E9638) appelle, pour chaque Robo, 0x020F3C84 si
-- S + 2 = 2 (dans le dé posé), rien si S + 2 = 1, UpdateRobo (0x020F5050) si S + 2 = 3 ; le
-- gestionnaire des phases 3 et 4 (0x020E8588) place les Robos dans leur dé et les fait sortir.
--
-- Deux photos par tour de boucle, pour les deux Robos (blocs S + 0x000..0x140, S + 0x2F0..0x380,
-- S + 0x3A90..0x3AD0) :
--   T : au début du tour (0x020E6824, avant le gestionnaire de la phase) ;
--   P : à l'entrée du pas du combat (0x020E9638, après le placement par le gestionnaire).
--
-- Scènes, depuis vrai-combat-depart.State : rien (A martelé 2/2 quand S + 2 = 2), gauche (face
-- du dessus), droite, sans_a, a_lent (A une image sur 16) ; de Start jusqu'à 90 images après
-- la sortie des deux Robos.
--
-- Sortie : traces/cube_robo.log
--   T;scène;image;tour;phase;état M;dé 0 (mode, face);dé 1 (mode, face)
--   R;scène;image;moment (T ou P);n°;mots S+0x000..0x13C;mots S+0x2F0..0x37C;mots S+0x3A90..0x3ACC
--   D;scène;image;dé (0 ou 1);mots dé + 0x000..0x1E8   les deux dés, au début du tour (ajout du
--                                                        pas 4b : le test place les Robos d'après eux)
--   K;scène;image;tenues;appuyées;relâchées      lecture de la manette du combat
--   #;scène;repère;image

local STATE = "C:/Emulators/BizHawk/NDS/State/vrai-combat-depart.State"
local OUT = "C:/hadron/traces/cube_robo.log"
local BUS = "ARM9 System Bus"
local SWITCH, STEP = 0x020E6824, 0x020E9638
local CUBES, MATCH_START, ROBO_SIZE_AT = 0x020EE770, 0x020E747C, 0x020E78B0
local MAX_FRAMES = 3000
local BLOCKS = { { 0x000, 0x140 }, { 0x2F0, 0x90 }, { 0x3A90, 0x40 } }

local log = assert(io.open(OUT, "w"))
local scene_name = "?"
local function write(tag, ...)
  log:write(table.concat({ tag, scene_name, emu.framecount(), ... }, ";"), "\n")
end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function u16(a) return memory.read_u16_le(a, BUS) end
local function s8(a) return memory.read_s8(a, BUS) end
local function u8(a) return memory.read_u8(a, BUS) end

local robos, M, pad_reads = {}, nil, 0

local function dump(moment)
  for n, s in ipairs(robos) do
    local parts = {}
    for _, b in ipairs(BLOCKS) do
      local bytes = memory.read_bytes_as_array(s + b[1], b[2], BUS)
      for k = 0, b[2] / 4 - 1 do
        local i = 4 * k + 1
        parts[#parts + 1] = hex(bytes[i] | (bytes[i + 1] << 8) | (bytes[i + 2] << 16) | (bytes[i + 3] << 24))
      end
    end
    write("R", moment, n, table.concat(parts, ";"))
  end
end

event.on_bus_exec(function()
  local base = reg(0)
  robos = { base, base + u32(ROBO_SIZE_AT) }
end, MATCH_START, "MatchStart")
event.on_bus_exec(function() M = reg(0) end, CUBES, "Cubes")

event.on_bus_exec(function()
  local sp = reg(13)
  local dice = "-;-"
  if M then
    dice = string.format("%d,%d;%d,%d", s32(M + 0x70 + 0xD8), s8(M + 0x70 + 0x4D),
      s32(M + 0x25C + 0xD8), s8(M + 0x25C + 0x4D))
  end
  write("T", u32(sp + 0x124), s32(reg(9)), M and s32(M + 0x454) or "-", dice)
  if #robos == 2 then dump("T") end
  if M then
    for i = 0, 1 do
      local bytes = memory.read_bytes_as_array(M + 0x70 + 0x1EC * i, 0x1EC, BUS)
      local words = {}
      for k = 0, 0x1EC / 4 - 1 do
        local j = 4 * k + 1
        words[#words + 1] = hex(bytes[j] | (bytes[j + 1] << 8) | (bytes[j + 2] << 16) | (bytes[j + 3] << 24))
      end
      write("D", i, table.concat(words, ";"))
    end
  end
end, SWITCH, "PhaseSwitch")

event.on_bus_exec(function()
  if #robos == 2 then dump("P") end
end, STEP, "Step")

local dest = nil
event.on_bus_exec(function() dest = reg(1); pad_reads = pad_reads + 1 end, 0x02027F30, "PadIn")
event.on_bus_exec(function()
  if dest == nil then return end
  write("K", hex(u16(dest + 4)), hex(u16(dest)), hex(u16(dest + 2)))
  dest = nil
end, 0x02028068, "PadOut")

local function flag(n) return robos[n] and s8(robos[n] + 2) or nil end
local function fired() return M ~= nil and s32(M + 0x454) >= 5 end

local function run(name, aim, mash)
  scene_name = name
  robos, M, pad_reads = {}, nil, 0
  assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
  write("#", "départ")
  local frame = 0
  local function advance(keys)
    if keys then joypad.set(keys) end
    emu.frameadvance()
    frame = frame + 1
  end
  advance({ Start = true })
  advance({ Start = true })
  while pad_reads == 0 and frame < MAX_FRAMES do advance(nil) end
  while not fired() and frame < MAX_FRAMES do advance(aim and { [aim] = true } or nil) end
  write("#", "tir")
  local k, out_at = 0, nil
  while frame < MAX_FRAMES do
    if flag(1) == 3 and flag(2) == 3 and not out_at then
      out_at = frame
      write("#", "deux Robos sortis")
    end
    if out_at and frame - out_at >= 90 then break end
    if flag(1) == 2 and mash then
      advance(mash(k))
      k = k + 1
    else
      advance(nil)
    end
  end
  write("#", "fin")
end

local function mash_2_2(k) return (k % 4) < 2 and { A = true } or nil end
local function mash_slow(k) return (k % 16) == 0 and { A = true } or nil end

run("rien", nil, mash_2_2)
run("gauche", "Left", mash_2_2)
run("droite", "Right", mash_2_2)
run("sans_a", nil, nil)
run("a_lent", nil, mash_slow)
log:close()
client.exit()
