-- Phase 8, sous-étape 5, palier 1 (EXP-034, relevé 1) : reconnaissance du lancement depuis le
-- cube, dans le vrai combat de vrai-combat-depart.State (stage001, adversaire TF_01 et son IA).
-- ROM USA. Lancé par l'assistant.
--
-- Lu dans le code (overlay 2, chargé en 0x020E2740) :
--   - boucle du combat 0x020E5CAC : en 0x020E6824, r0 = [r9] = phase (r9 = combat + 0x34),
--     puis aiguillage (0x020E682C) : phase 0 → 0x020E8C60 (intro), 1 → 0x020E8A0C (canon et
--     vol), 2 → 0x020E8484 (départ direct ?), 3 et 4 → 0x020E8588 (Robos dans les cubes) ;
--     compteur de boucle [sp + 0x124] ; état rendu par les cubes en phase 1 : [sp + 0x130] ;
--   - gestionnaire des cubes M : 0x020EE770(M, entrée joueur 1, entrée joueur 2), automate
--     M + 0x454 (0 à 9), compte à rebours u16 M + 0x44C, cubes en M + 0x70 et M + 0x25C ;
--   - Robos : base (r0 de 0x020E747C, départ du combat) + i × [0x020E78B0] ; S + 2 = 1 dans le
--     cube, 2 en sortie, 3 dehors (0x020E8588).
--
-- Premier essai (2026-11-18) : le canon vise pendant l'état 4 des cubes (≈ 75 tours) et le cube
-- posé met le Robo à S + 2 = 2 (état 38) ; la croix y était relâchée dès l'état 3 et A n'était
-- martelé qu'à S + 2 = 1 (le vol). Corrigé : croix tenue jusqu'au tir (M + 0x454 ≥ 5), A
-- martelé quand S + 2 = 2.
--
-- Scènes, chacune depuis vrai-combat-depart.State (Start lance) :
--   rien         aucune touche pendant l'intro et le canon ; A martelé (2/2) dans le cube posé
--   gauche       croix gauche tenue jusqu'au tir des cubes (M + 0x454 ≥ 5), puis comme rien
--   droite       croix droite, idem
--   haut         croix haut, idem
--   bas          croix bas, idem
--   sans_a       aucune touche du tout (sortie du cube sans A)
--   a_intro      A pendant 2 images, 10 images après la 1re lecture de la manette, puis comme rien
--   a_canon      A pendant 2 images, 20 images après le début du canon (M + 0x454 = 4)
--   a_lent       comme rien, mais A une image sur 16 dans le cube posé
--   a_tenu       comme rien, mais A tenu dans le cube posé
--   chance_67    A appuyé quand le minuteur du canon (u16 M + 0x44A) vaut 67 (trop tôt, d'après
--                le code : la chance de puissance se referme sans rien donner)
--   chance_68    A appuyé au minuteur 68 (puissance attendue : M + 0x48 = 0x6000)
--   chance_75    A appuyé au minuteur 75 (le dernier tour)
--   a_canon_tenu A tenu pendant tout le canon (rotation rapide du dé, 7,0)
-- Fin d'une scène : 120 images après que les deux Robos ont S + 2 = 3, ou MAX_FRAMES.
--
-- Sortie : traces/cube_probe.log
--   T;scène;image;tour;phase;état phase 1 [sp+0x130];minuteur combat+0x38;M+0x454;u16 M+0x44C
--                                                   chaque tour de boucle (0x020E6824)
--   I;scène;image;M;entrée 1;entrée 2               entrée de 0x020EE770 (chaque appel)
--   Z;scène;image;M;mots M+0x000..0x49C             premier appel de la scène
--   O;scène;image;décalage;valeur                   mot de M changé depuis l'appel précédent
--   W;scène;image;valeur;pc;lr                      écriture de la phase (combat + 0x34)
--   F;scène;image;n°;S;S+2;état S+0x48;position(3);élan(3)   chaque image, les deux Robos
--   K;scène;image;tenues;appuyées;relâchées         lecture de la manette du combat
--   S;scène;image;appelant;graine                   RandSeed
--   R;scène;image;appelant;max;résultat             RandNext
--   #;scène;repère;image
-- Captures : traces/cube_probe_<scène>_<image>.png
--
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py cube_probe.lua) :
--   EmuHawk.exe --lua=C:/hadron/tools/bizhawk-lua/cube_probe.lua
--     C:/hadron/rom/cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/vrai-combat-depart.State"
local OUT = "C:/hadron/traces/cube_probe"
local BUS = "ARM9 System Bus"
local SWITCH = 0x020E6824
local CUBES = 0x020EE770
local MATCH_START = 0x020E747C
local ROBO_SIZE_AT = 0x020E78B0
local M_BYTES = 0x4A0
local MAX_FRAMES = 2600

local log = assert(io.open(OUT .. ".log", "w"))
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

-- État de la scène en cours.
local robos = {}       -- les deux Robos (adresses), connus au départ du combat
local M = nil          -- le gestionnaire des cubes
local m_prev = nil     -- ses mots au dernier appel
local pad_reads = 0
local watched = {}     -- adresses de phase déjà guettées

-- Le départ du combat : les deux Robos.
event.on_bus_exec(function()
  local base = reg(0)
  local size = u32(ROBO_SIZE_AT)
  robos = { base, base + size }
  write("#", "Robos", hex(robos[1]), hex(robos[2]))
end, MATCH_START, "MatchStart")

-- Chaque tour de boucle, juste avant l'aiguillage selon la phase.
event.on_bus_exec(function()
  local phase_at = reg(9)
  local sp = reg(13)
  local m_state, m_count = "-", "-"
  if M then m_state, m_count = s32(M + 0x454), u16(M + 0x44C) end
  write("T", u32(sp + 0x124), s32(phase_at), s32(sp + 0x130), s32(phase_at + 4), m_state, m_count)
  if not watched[phase_at] then
    watched[phase_at] = true
    event.on_bus_write(function(_, value)
      write("W", hex(value or u32(phase_at)), hex((reg(15) - 8)), hex(reg(14)))
    end, phase_at, "Phase" .. hex(phase_at))
  end
end, SWITCH, "PhaseSwitch")

-- Le gestionnaire des cubes : ses entrées, et ce qui a changé dans son objet.
event.on_bus_exec(function()
  M = reg(0)
  write("I", hex(M), hex(reg(1)), hex(reg(2)))
  local bytes = memory.read_bytes_as_array(M, M_BYTES, BUS)
  local words = {}
  for k = 0, M_BYTES / 4 - 1 do
    local i = 4 * k + 1
    words[k] = bytes[i] | (bytes[i + 1] << 8) | (bytes[i + 2] << 16) | (bytes[i + 3] << 24)
  end
  if m_prev == nil then
    local all = {}
    for k = 0, M_BYTES / 4 - 1 do all[#all + 1] = hex(words[k]) end
    write("Z", hex(M), table.concat(all, ";"))
  else
    for k = 0, M_BYTES / 4 - 1 do
      if words[k] ~= m_prev[k] then write("O", string.format("%X", 4 * k), hex(words[k])) end
    end
  end
  m_prev = words
end, CUBES, "Cubes")

-- La manette du combat.
local dest = nil
event.on_bus_exec(function() dest = reg(1); pad_reads = pad_reads + 1 end, 0x02027F30, "PadIn")
event.on_bus_exec(function()
  if dest == nil then return end
  write("K", hex(u16(dest + 4)), hex(u16(dest)), hex(u16(dest + 2)))
  dest = nil
end, 0x02028068, "PadOut")

-- Le générateur : graine et tirages, avec l'appelant.
event.on_bus_exec(function() write("S", hex(reg(14) - 4), hex(reg(0))) end, 0x0203FFC8, "RandSeed")
local draw = nil
event.on_bus_exec(function() draw = { hex(reg(14) - 4), hex(reg(0)) } end, 0x0203FF74, "RandIn")
event.on_bus_exec(function()
  if draw == nil then return end
  write("R", draw[1], draw[2], hex(reg(0)))
  draw = nil
end, 0x0203FFB0, "RandOut")

-- Une image : les touches, puis les deux Robos.
local frame = 0
local shot_every = 30
local function advance(buttons)
  if buttons then joypad.set(buttons) end
  emu.frameadvance()
  frame = frame + 1
  for n, s in ipairs(robos) do
    write("F", n, hex(s), s8(s + 2), s32(s + 0x48), s32(s + 0x70), s32(s + 0x74), s32(s + 0x78),
      s32(s + 0x7C), s32(s + 0x80), s32(s + 0x84))
  end
  if frame % shot_every == 0 then
    client.screenshot(string.format("%s_%s_%04d.png", OUT, scene_name, frame))
  end
end
local function cube_flag(n) return robos[n] and s8(robos[n] + 2) or nil end
local function fired() return M ~= nil and s32(M + 0x454) >= 5 end
local function aiming() return M ~= nil and s32(M + 0x454) == 4 end

-- Une scène. `aim` : la touche tenue jusqu'au tir des cubes ; `a_intro` : A au début ;
-- `a_canon` : A pendant le canon (vrai : 2 images ; "tenu" : tout le canon) ; `a_tick` : A
-- tenu tant que le minuteur du canon vaut cette valeur ; `mash(k)` : les touches de la k-ième
-- image passée dans le cube posé (nil : rien).
local function run(name, aim, a_intro, mash, shots, a_canon, a_tick)
  scene_name, frame, shot_every = name, 0, shots
  robos, M, m_prev, pad_reads = {}, nil, nil, 0
  assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
  write("#", "départ")
  advance({ Start = true })
  advance({ Start = true })
  while pad_reads == 0 and frame < MAX_FRAMES do advance(nil) end
  write("#", "première lecture de la manette")
  local first_read, canon_at = frame, nil
  while not fired() and frame < MAX_FRAMES do
    local keys = nil
    if aim then keys = { [aim] = true } end
    if a_intro and frame - first_read >= 10 and frame - first_read < 12 then
      keys = keys or {}
      keys.A = true
    end
    if aiming() and not canon_at then
      canon_at = frame
      write("#", "canon")
    end
    if a_canon == true and canon_at and frame - canon_at >= 20 and frame - canon_at < 22 then
      keys = keys or {}
      keys.A = true
    end
    if a_canon == "tenu" and canon_at then
      keys = keys or {}
      keys.A = true
    end
    if a_tick and aiming() and u16(M + 0x44A) == a_tick then
      keys = keys or {}
      keys.A = true
    end
    advance(keys)
  end
  write("#", "tir")
  local k, seen_cube, out_at = 0, false, nil
  while frame < MAX_FRAMES do
    local ours, theirs = cube_flag(1), cube_flag(2)
    if ours == 2 and not seen_cube then
      seen_cube = true
      write("#", "cube posé")
    end
    if ours == 3 and theirs == 3 and not out_at then
      out_at = frame
      write("#", "deux Robos sortis")
    end
    if out_at and frame - out_at >= 120 then break end
    if ours == 2 and mash then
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
local function held(_) return { A = true } end

run("rien", nil, false, mash_2_2, 30)
run("gauche", "Left", false, mash_2_2, 30)
run("droite", "Right", false, mash_2_2, 30)
run("haut", "Up", false, mash_2_2, 90)
run("bas", "Down", false, mash_2_2, 90)
run("sans_a", nil, false, nil, 90)
run("a_intro", nil, true, mash_2_2, 90)
run("a_canon", nil, false, mash_2_2, 90, true)
run("a_lent", nil, false, mash_slow, 90)
run("a_tenu", nil, false, held, 90)
run("chance_67", nil, false, mash_2_2, 90, nil, 67)
run("chance_68", nil, false, mash_2_2, 90, nil, 68)
run("chance_75", nil, false, mash_2_2, 90, nil, 75)
run("a_canon_tenu", nil, false, mash_2_2, 90, "tenu")
log:close()
client.exit()
