-- Phase 9, sous-étape 4 (EXP-041, palier A) : la fin du combat après un vrai coup de grâce,
-- en trois scènes. ROM USA. Lancé par l'assistant. Aucun appel externe.
--
-- Image : end_probe.lua sans raccourci. Le perdant prend un vrai coup à 1 PV (il fait sa chute),
-- et on regarde, image par image, le jeu dérouler la fin jusqu'aux écrans de résultats.
--
-- Scènes, chacune depuis vrai-combat-deploye.State (vrai combat stage001 contre TF_01) :
--   parfaite : l'adversaire à 1 PV, son IA muette (il ne nous touche jamais) ; nous tirons des
--              rafales jusqu'au KO ;
--   touchee  : pareil, nos PV écrits à 999 sur 1 000 (le développeur : une victoire après un
--              coup reçu n'affiche pas « PERFECT » ; PV ou coup reçu, qu'est-ce qui compte ?) ;
--   defaite  : nos PV à 1, l'IA de l'adversaire active ; nous restons près de lui, manette
--              vide, jusqu'à son coup (comme hurt_real.lua).
-- Placement : nous à 25 unités de l'adversaire, vers le centre de l'arène, à sa hauteur (comme
-- ko_probe.lua, PLACE_NEAR), et de nouveau toutes les 120 images tant que le combat dure.
-- Après le KO (phase 6) : QUIET secondes sans toucher, une capture toutes les 10 images ; puis
-- A une image toutes les 2 s, une capture toutes les 30 images, jusqu'à SECONDS secondes.
--
-- Sortie : traces/end_film/end_film.log
--   #;scène;nom;image   #;KO;image   #;fin;nom;image
--   P;image;position(3)            notre placement
--   L;image;appelant;chemin        fichier chargé (0x0203F4FC)
--   F;image;phase                  changement de la phase du combat [combat + 0x34]
--   W;image;résultat               verdict rangé (0x020E8410 : 2 victoire, 4 défaite)
--   H;image;PV nous;PV adversaire  à chaque changement de PV pendant le combat
--   A;image                        A appuyé
--   S;image;fichier                capture (256 × 384)
-- Le dossier traces/end_film/ doit exister.
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/end_film.lua" "C:/hadron/rom/cra-usa.nds"

local STATE = "C:/Emulators/BizHawk/NDS/State/vrai-combat-deploye.State"
local DIR = "C:/hadron/traces/end_film/"
local BUS = "ARM9 System Bus"
local S = 0x021C0614
local S2 = 0x021C40E0
local COMBAT = 0x021C9A3C
-- END_QUIET, END_SECONDS : posés par un script d'appel (end_panel.lua) pour changer ces durées.
local QUIET = END_QUIET or 40
local SECONDS = END_SECONDS or 70
local FIGHT_LIMIT = 9000
local SCENES = END_SCENES or {
  { name = "parfaite", foe_hp = 1, our_hp = nil, mute = true },
  { name = "touchee", foe_hp = 1, our_hp = 999, mute = true },
  { name = "defaite", foe_hp = nil, our_hp = 1, mute = false },
}

local log = assert(io.open(DIR .. (END_LOG or "end_film.log"), "w"))
local scene = nil
local mute = false
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function i32(addr) return memory.read_s32_le(addr, BUS) end
local function read_text(addr)
  local chars = {}
  for i = 0, 95 do
    local c = memory.read_u8(addr + i, BUS)
    if c == 0 then break end
    chars[#chars + 1] = string.char(c)
  end
  return table.concat(chars)
end

event.on_bus_exec(function()
  if scene == nil then return end
  log:write("L;", emu.framecount(), ";", hex(reg(14)), ";", read_text(reg(0)), "\n")
end, 0x0203F4FC, "Load")

event.on_bus_exec(function()
  if scene == nil then return end
  log:write("W;", emu.framecount(), ";", memory.read_s32_le(reg(7) + 0xC4, BUS), "\n")
end, 0x020E8410, "Result")

-- END_SOUND (EXP-057, pas 2d2) : les sons demandés, en lignes s…;image;… (sound_hooks.lua),
-- pendant les scènes seulement.
if END_SOUND then
  dofile("C:/hadron/tools/bizhawk-lua/sound_hooks.lua")
  sound_hooks(function(fields)
    if scene == nil then return end
    log:write(fields[1], ";", emu.framecount(), ";", table.concat(fields, ";", 2), "\n")
  end, function(n)
    return memory.read_u32_le((n == 1 and S or S2) + 0x304 + 0x734, BUS)
  end)
end

-- L'IA de l'adversaire muette (comme react_film.lua) : ses touches effacées à l'entrée de
-- chacun de ses UpdateRobo.
event.on_bus_exec(function()
  if not mute or reg(0) ~= S2 then return end
  memory.write_u16_le(S2 + 0x3ABC, 0, BUS)
  memory.write_u16_le(S2 + 0x3ABE, 0, BUS)
  memory.write_u16_le(S2 + 0x3AC0, 0, BUS)
end, 0x020F5050, "Mute")

-- Nous à 25 unités de l'adversaire, vers le centre de l'arène, à sa hauteur.
local function approach()
  local fx, fy, fz = i32(S2 + 0x70), i32(S2 + 0x74), i32(S2 + 0x78)
  local d = math.sqrt(fx * fx + fz * fz)
  local k = d > 0 and 25 * 4096 / d or 0
  local p = { math.floor(fx - fx * k), fy, math.floor(fz - fz * k) }
  for i, c in ipairs(p) do memory.write_s32_le(S + 0x70 + 4 * (i - 1), c, BUS) end
  log:write("P;", emu.framecount(), ";", table.concat(p, ";"), "\n")
end

-- END_SHOTS = false (posé par un script d'appel, comme end_camera.lua) : pas de captures.
local function shot(every, frames)
  if END_SHOTS == false then return end
  if frames % every == 0 then
    local file = DIR .. scene .. "_" .. emu.framecount() .. ".png"
    client.screenshot(file)
    log:write("S;", emu.framecount(), ";", file, "\n")
  end
end

for _, sc in ipairs(SCENES) do
  assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
  scene = sc.name
  mute = sc.mute
  log:write("#;scène;", scene, ";", emu.framecount(), "\n")
  if sc.foe_hp then memory.write_s32_le(S2 + 0x34, sc.foe_hp, BUS) end
  if sc.our_hp then memory.write_s32_le(S + 0x34, sc.our_hp, BUS) end
  approach()
  -- Le combat, jusqu'au KO (phase 6).
  local phase = i32(COMBAT + 0x34)
  log:write("F;", emu.framecount(), ";", phase, "\n")
  local hp = { i32(S + 0x34), i32(S2 + 0x34) }
  log:write("H;", emu.framecount(), ";", hp[1], ";", hp[2], "\n")
  local frames = 0
  while phase ~= 6 and frames < FIGHT_LIMIT do
    -- Victoire : rafales (B 2 images, 14 de vol) ; défaite : manette vide.
    -- sc.wait (posé par un script d'appel, end_rules.lua) : images sans tirer au début.
    local fire = sc.foe_hp ~= nil and frames >= (sc.wait or 0) and frames % 16 < 2
    joypad.set(fire and { B = true } or {})
    emu.frameadvance()
    frames = frames + 1
    if frames % 120 == 0 then approach() end
    local now = { i32(S + 0x34), i32(S2 + 0x34) }
    if now[1] ~= hp[1] or now[2] ~= hp[2] then
      hp = now
      log:write("H;", emu.framecount(), ";", hp[1], ";", hp[2], "\n")
    end
    local p = i32(COMBAT + 0x34)
    if p ~= phase then
      phase = p
      log:write("F;", emu.framecount(), ";", phase, "\n")
    end
    shot(60, frames)
  end
  log:write("#;KO;", emu.framecount(), "\n")
  -- La fin.
  frames = 0
  while frames < SECONDS * 60 do
    -- END_INPUT(scène, images depuis le KO) : posé par un script d'appel, rend les touches de
    -- l'image (nil = la règle d'ici : A une image toutes les 2 s après QUIET secondes).
    local keys = END_INPUT and END_INPUT(scene, frames)
    local press = frames >= QUIET * 60 and frames % 120 == 0
    if keys == nil then keys = press and { A = true } or {} end
    joypad.set(keys)
    if keys.A then log:write("A;", emu.framecount(), "\n") end
    emu.frameadvance()
    frames = frames + 1
    local p = i32(COMBAT + 0x34)
    if p ~= phase then
      phase = p
      log:write("F;", emu.framecount(), ";", phase, "\n")
    end
    shot(frames < QUIET * 60 and 10 or 30, frames)
  end
  log:write("#;fin;", scene, ";", emu.framecount(), "\n")
end
scene = nil
log:close()
client.exit()
