-- Phase 8, sous-étape 5, palier 4, pas 4c (EXP-034, relevé 7) : la pose du Robo dans son dé,
-- pour vérifier H-026 (le bit 0 des pistes des animations DICE_* = « pose du modèle »). ROM USA.
-- Lancé par l'assistant.
--
-- Les matrices que la pose range et que les rappels du dessin relisent (comme pose_probe.lua,
-- EXP-019) : le coude gauche (case 30, 0x020FA820, r4 = Robo, sp + 0xC) et le bout du canon
-- (case 25, 0x020E979C, r5 = Robo, sp + 0x4C) ; avec S + 2, l'horloge S + 0x5C, la position et
-- la rotation S + 0x104 du Robo.
--
-- Scènes, depuis vrai-combat-depart.State : rien et droite (A martelé 2/2 dans le dé) ; bb_01 :
-- comme rien, notre Robo équipé du corps BB_01 (equip_body.lua) : pour SP_07 et TF_01, lire le
-- bit 0 comme « identité » ou « pose du modèle » donne la même pose ; pour BB_01 non (os 7, 12) ;
-- de Start jusqu'à 30 images après la sortie des deux Robos.
--
-- Sortie : traces/cube_pose.log
--   M;scène;image;n°;où (gauche | canon);S+2;horloge;animation S+0x4C;position (3);rotation (9);
--     matrice (12)
--   #;scène;repère;image

local STATE = "C:/Emulators/BizHawk/NDS/State/vrai-combat-depart.State"
local OUT = "C:/hadron/traces/cube_pose.log"
local BUS = "ARM9 System Bus"
local MATCH_START, ROBO_SIZE_AT, CUBES = 0x020E747C, 0x020E78B0, 0x020EE770
local MAX_FRAMES = 3000

local log = assert(io.open(OUT, "w"))
local scene_name = "?"
local function write(tag, ...)
  log:write(table.concat({ tag, scene_name, emu.framecount(), ... }, ";"), "\n")
end
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function s8(a) return memory.read_s8(a, BUS) end
local function words(addr, n)
  local out = {}
  for i = 0, n - 1 do out[#out + 1] = s32(addr + 4 * i) end
  return table.concat(out, ";")
end

local robos, M, pad_reads = {}, nil, 0
event.on_bus_exec(function()
  local base = reg(0)
  robos = { base, base + u32(ROBO_SIZE_AT) }
end, MATCH_START, "MatchStart")
event.on_bus_exec(function() M = reg(0) end, CUBES, "Cubes")
event.on_bus_exec(function() pad_reads = pad_reads + 1 end, 0x02027F30, "PadIn")

local function matrix(tag, robo_reg, offset)
  return function()
    local s = reg(robo_reg)
    for n, r in ipairs(robos) do
      if r == s then
        write("M", n, tag, s8(s + 2), s32(s + 0x5C), s32(s + 0x4C), words(s + 0x70, 3), words(s + 0x104, 9),
          words(reg(13) + offset, 12))
      end
    end
  end
end
event.on_bus_exec(matrix("gauche", 4, 0xC), 0x020FA820, "MatLeft")
event.on_bus_exec(matrix("canon", 5, 0x4C), 0x020E979C, "MatGun")

local function flag(n) return robos[n] and s8(robos[n] + 2) or nil end
local function fired() return M ~= nil and s32(M + 0x454) >= 5 end

-- Dans vrai-combat-depart.State, la case du garage (equip_body.lua) n'est plus lue : le nom du
-- corps est aussi en 0x020B733C et 0x020B7344 (suivis de « try001 » : la demande de combat ?) et
-- dans des jeux d'équipement (0x020CC014…) ; find_body_name.lua. On les réécrit tous les trois.
local NAME_SLOTS = { 0x020B733C, 0x020B7344, 0x020CC014 }
local function equip_body(name)
  for _, addr in ipairs(NAME_SLOTS) do
    for i = 0, 7 do
      local c = (i < #name) and string.byte(name, i + 1) or 0
      memory.write_u8(addr + i, c, BUS)
    end
  end
end

local function run(name, aim, body)
  scene_name = name
  robos, M, pad_reads = {}, nil, 0
  assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
  if body then equip_body(body) end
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
  local k, out_at = 0, nil
  while frame < MAX_FRAMES do
    if flag(1) == 3 and flag(2) == 3 and not out_at then out_at = frame end
    if out_at and frame - out_at >= 30 then break end
    if flag(1) == 2 then
      advance((k % 4) < 2 and { A = true } or nil)
      k = k + 1
    else
      advance(nil)
    end
  end
  write("#", "fin")
end

run("rien", nil)
run("droite", "Right")
run("bb_01", nil, "BB_01")
log:close()
client.exit()
