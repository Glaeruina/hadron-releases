-- Phase 8, sous-étape 5, palier 6 (EXP-034, relevé 11) : les coups reçus pendant le
-- déploiement (Robo encore dans son dé ouvert, S + 2 = 2). ROM USA. Lancé par l'assistant.
--
-- Demande du développeur : un Robo qui se déploie doit pouvoir être blessé. Questions : une
-- balle touche-t-elle un Robo dans son dé ? Qui ouvre sa boîte aux lettres (S + 0x374), et
-- quand ses PV (S + 0x34) baissent-ils ? Réagit-il ?
--
-- Scènes, depuis vrai-combat-depart.State :
--   tir    : A martelé 2/2 dans le dé (nous sortons les premiers) ; à notre sortie, notre
--            Robo est déplacé en mémoire à 12 unités du dé de l'adversaire (x et z, sa hauteur
--            gardée), puis B tapé une image sur 10, sur l'adversaire encore dans son dé ;
--   subir  : aucune touche (l'adversaire sort le premier) ; à sa sortie, il est déplacé de
--            même près de notre dé : son IA nous touche-t-elle pendant notre déploiement ?
--   charge : comme tir, mais X (l'attaque chargée) tapé une image sur 20 tant que
--            l'adversaire est dans son dé (H-060, 2026-11-22) : la charge le touche-t-elle ?
-- De Start jusqu'à 200 images après la sortie des deux Robos.
--
-- Sortie : traces/cube_hit_h060.log (traces/cube_hit.log : la première version, sans la
-- scène charge ni les 4 dernières cases de T)
--   T;scène;image;tour;phase;puis pour chaque Robo : S+2;PV;état;S+4;12 mots de la boîte;
--     S+0 (adversaire en vue);S+5 (phase de la charge);S+6 (déjà touché);S+9 (invulnérable);
--     place S+0x70 (x;y;z) et centre S+0x308 (x;y;z), fx32 bruts
--   A;scène;image;Robo touché (1, 2 ou ?);appelant;genre;attaque     entrée d'AddHit
--   H;scène;image;Robo (r9);appelant;PV avant                         retrait des PV (0x020F8404)
--   C;scène;image;Robo;appelant                                       entrée de ClearHit
--   #;scène;repère;image

local STATE = "C:/Emulators/BizHawk/NDS/State/vrai-combat-depart.State"
local OUT = "C:/hadron/traces/cube_hit_h060.log"
local BUS = "ARM9 System Bus"
local SWITCH, MATCH_START, ROBO_SIZE_AT = 0x020E6824, 0x020E747C, 0x020E78B0
local ADD_HIT, CLEAR_HIT, TAKE_HP = 0x020F13A4, 0x020F1384, 0x020F8404
local BOX = 0x374
local MAX_FRAMES = 3500
local AFTER_EXIT = 200

local log = assert(io.open(OUT, "w"))
local scene_name = "?"
local function write(tag, ...)
  log:write(table.concat({ tag, scene_name, emu.framecount(), ... }, ";"), "\n")
end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function s8(a) return memory.read_s8(a, BUS) end

local robos, pad_reads, phase_at = {}, 0, nil
local function phase() return phase_at and s32(phase_at) or -1 end
-- Le Robo dont `addr` est l'objet S (ou la boîte, `S + 0x374`).
local function which(addr, offset)
  for n, s in ipairs(robos) do
    if addr == s + offset then return n end
  end
  return "?"
end

event.on_bus_exec(function()
  local base = reg(0)
  robos = { base, base + u32(ROBO_SIZE_AT) }
end, MATCH_START, "MatchStart")

event.on_bus_exec(function()
  phase_at = reg(9)
  if #robos < 2 then return end
  local parts = { u32(reg(13) + 0x124), phase() }
  for _, s in ipairs(robos) do
    parts[#parts + 1] = s8(s + 2)
    parts[#parts + 1] = s32(s + 0x34)
    parts[#parts + 1] = s32(s + 0x48)
    parts[#parts + 1] = s8(s + 4)
    for k = 0, 11 do parts[#parts + 1] = hex(u32(s + BOX + 4 * k)) end
    -- Les conditions du test de touche de l'attaque chargée (UpdateRobo, pseudo-C, H-060).
    for _, off in ipairs({ 0, 5, 6, 9 }) do parts[#parts + 1] = memory.read_u8(s + off, BUS) end
    -- La place (S + 0x70) et le centre du corps (S + 0x308), fx32 bruts (H-060).
    for _, off in ipairs({ 0x70, 0x74, 0x78, 0x308, 0x30C, 0x310 }) do parts[#parts + 1] = s32(s + off) end
  end
  write("T", table.concat(parts, ";"))
end, SWITCH, "PhaseSwitch")

event.on_bus_exec(function()
  local sp = reg(13)
  write("A", which(reg(0), BOX), hex(reg(14)), reg(1), u32(sp))
end, ADD_HIT, "AddHit")
event.on_bus_exec(function()
  local s = reg(9)
  write("H", which(s, 0), hex(reg(14)), (#robos == 2) and s32(s + 0x34) or "-")
end, TAKE_HP, "TakeHp")
event.on_bus_exec(function()
  write("C", which(reg(0), BOX), hex(reg(14)))
end, CLEAR_HIT, "ClearHit")

event.on_bus_exec(function() pad_reads = pad_reads + 1 end, 0x02027F30, "PadIn")

local function flag(n) return robos[n] and s8(robos[n] + 2) or nil end

-- Déplace le Robo `mover` à 12 unités (en x) du Robo `anchor`, sa hauteur gardée ; la
-- position d'avant (S + 0x88) suit, pour ne pas fabriquer d'élan.
local function bring(mover, anchor)
  local s, a = robos[mover], robos[anchor]
  local x, z = s32(a + 0x70) + 12 * 4096, s32(a + 0x78)
  for _, off in ipairs({ 0x70, 0x88 }) do
    memory.write_s32_le(s + off, x, BUS)
    memory.write_s32_le(s + off + 8, z, BUS)
  end
  write("#", "Robo " .. mover .. " déplacé près du Robo " .. anchor)
end

-- `shoot` : la touche tapée après notre sortie (B une image sur 10 ; X une image sur 20,
-- seulement tant que l'adversaire est dans son dé), ou rien.
local function run(name, mash, shoot, brought)
  scene_name = name
  robos, pad_reads, phase_at = {}, 0, nil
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
  local k, out_at, moved = 0, nil, false
  while frame < MAX_FRAMES do
    if brought and not moved and flag(brought[1]) == 3 and flag(brought[2]) == 2 then
      bring(brought[1], brought[2])
      moved = true
    end
    if flag(1) == 3 and flag(2) == 3 and not out_at then
      out_at = frame
      write("#", "deux Robos sortis")
    end
    if out_at and frame - out_at >= AFTER_EXIT then break end
    local keys = {}
    if mash and flag(1) == 2 then
      if (k % 4) < 2 then keys.A = true end
      k = k + 1
    end
    if shoot == "B" and flag(1) == 3 and frame % 10 == 0 then keys.B = true end
    if shoot == "X" and flag(1) == 3 and flag(2) == 2 and frame % 20 == 0 then keys.X = true end
    advance(keys)
  end
  write("#", "fin")
end

run("tir", true, "B", { 1, 2 })
run("subir", false, nil, { 2, 1 })
run("charge", true, "X", { 1, 2 })
log:close()
client.exit()
