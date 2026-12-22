-- Phase 11 (menu de pause, partie a) : le menu de pause du combat, vu pour la première fois.
-- ROM USA. Lancé par l'assistant. Aucun appel externe.
--
-- Image : en plein combat on appuie sur Start, puis on essaie chaque chemin du menu (Continue,
-- Quit puis No, Quit puis Yes, les lignes du milieu, B), avec une photo à chaque image et ce
-- que le jeu range dans sa mémoire (phase du combat, mise en page et choix du menu).
--
-- Code lu (EXP-056, docs du menu dans PLAN.md, Phase 11) :
--   CombatCheckPauseStart 0x020E7E04 (r0 Fight, r1 Hud, r2 → phase) : appelée à chaque tour des
--     phases 2 et 5 ; Start garde la phase en Bout + 0x30 et passe en 0x12 ;
--   HudPauseMenuToggle 0x020FEC20 (r0 Hud, r1 0 ouvre / 1, 2 ferme, r2) ;
--   PhasePause 0x020E7C3C ; ListMenuPlaySe 0x02099E18 (r0 : 0 validation, 1 annulation,
--     2 déplacement) ; StageSePlay 0x02035650 (r1 : case du son de l'arène).
--   Hud + 0x038 → Match (+ 0xCC = mode du match), + 0x368 mise en page, + 0x36C mise en page
--     gardée, + 0x370 menu ouvert, + 0x374 choix, + 0x590 r2 du dernier Toggle.
--
-- Scènes (touches tenues HOLD images, le combat fait un tour toutes les 2 images) :
--   vrai combat (vrai-combat-deploye.State, stage001 contre TF_01), Start après WAIT images :
--     continue  : A (Continue, la ligne 0)
--     cancel    : B
--     quit_no   : Haut (la dernière ligne, Quit ; la liste boucle), A, Bas, A
--     quit_yes  : Haut, A, A (Yes, la ligne 0 de la confirmation)
--     row1      : Bas, A, puis B et A (au cas où une page ou une confirmation s'ouvre)
--     row2      : Bas, Bas, A, puis B et A
--   entraînement (combat-depart.State, menu du garage, R) : Start dès la phase 5 + WAIT.
--
-- Sortie : traces/pause_probe/pause_probe.log
--   #;scène;nom;image
--   C;image;Fight;Hud;adresse de la phase;mode du match     au premier CombatCheckPauseStart
--   K;image;touches                                        touches posées
--   T;image;r1;r2;mise en page;ouvert                       HudPauseMenuToggle (entrée)
--   E;image;n                                               ListMenuPlaySe
--   Z;image;case                                            StageSePlay
--   P;image;n                                               PhasePause, à sa première entrée
--   M;image;phase;phase gardée (Bout + 0x30, Bout = Fight + 0x9428);page;page gardée;ouvert;choix;+0x594;
--     effet actif;état;compteur   à chaque changement
--   B;image;pas;écran                                       BgEffectStep (entrée)
--   S;image;fichier                                         capture (<scène>_<image>.png)
-- Le dossier traces/pause_probe/ doit exister.
-- Lancement (par l'assistant, après python -I tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/pause_probe.lua" "C:/hadron/rom/cra-usa.nds"

-- Variante partie c : pause_probe2d.lua (PAUSE_PROBE2D, images où relever l'état 2D).
local REAL = "C:/Emulators/BizHawk/NDS/State/vrai-combat-deploye.State"
local TRAINING = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local DIR = PAUSE_DIR or "C:/hadron/traces/pause_probe/"
local BUS = "ARM9 System Bus"
local HOLD = 3
local WAIT = 30

-- Chaque scène : sa sauvegarde, puis la suite des gestes { attente avant, touche }.
local SCENES = {
  { "continue", REAL, { { 60, "A" } }, 120 },
  { "cancel", REAL, { { 60, "B" } }, 120 },
  { "quit_no", REAL, { { 60, "Up" }, { 20, "A" }, { 60, "Down" }, { 20, "A" } }, 120 },
  { "quit_yes", REAL, { { 60, "Up" }, { 20, "A" }, { 60, "A" } }, 600 },
  { "row1", REAL, { { 60, "Down" }, { 20, "A" }, { 90, "B" }, { 60, "A" } }, 600 },
  { "row2", REAL, { { 60, "Down" }, { 20, "Down" }, { 20, "A" }, { 90, "B" }, { 60, "A" } }, 600 },
  { "training", TRAINING, {}, 400 },
}

-- PAUSE_PROBE2D (partie c) : l'état 2D complet (probe2d.lua) à ces images, une scène à la fois,
-- dans PAUSE_DIR/<scène>_<N>/ (dossiers à créer avant).
if PAUSE_PROBE2D then
  PROBE2D_AT = PAUSE_PROBE2D
  PROBE2D_DIR = DIR
  PROBE2D_LIBRARY = true
  dofile("C:/hadron/tools/bizhawk-lua/probe2d.lua")
  local only = {}
  for name, _ in pairs(PAUSE_PROBE2D) do
    for _, sc in ipairs(SCENES) do
      if sc[1] == name then only[#only + 1] = sc end
    end
  end
  SCENES = only
end

-- PAUSE_ONLY : ces scènes seules.
if PAUSE_ONLY then
  local only = {}
  for _, sc in ipairs(SCENES) do
    if PAUSE_ONLY[sc[1]] then only[#only + 1] = sc end
  end
  SCENES = only
end

local log = assert(io.open(DIR .. "pause_probe.log", "w"))
local scene = nil
local hud, phase_at, bout, paused_seen = nil, nil, nil, false
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function frame() return emu.framecount() end

event.on_bus_exec(function()
  if scene == nil or hud ~= nil then return end
  hud, phase_at, bout = reg(1), reg(2), reg(0) + 0x9428
  local match = memory.read_u32_le(hud + 0x38, BUS)
  log:write("C;", frame(), ";", hex(reg(0)), ";", hex(hud), ";", hex(phase_at), ";",
    memory.read_s32_le(match + 0xCC, BUS), ";bout ", hex(bout), "\n")
end, 0x020E7E04, "PauseCheck")

event.on_bus_exec(function()
  if scene == nil then return end
  local h = reg(0)
  log:write("T;", frame(), ";", reg(1), ";", reg(2), ";", memory.read_s32_le(h + 0x368, BUS), ";",
    memory.read_s32_le(h + 0x370, BUS), "\n")
end, 0x020FEC20, "PauseToggle")

event.on_bus_exec(function()
  -- Hors combat, l'ov002 n'est pas chargé : l'adresse est celle d'un autre overlay.
  if scene == nil or hud == nil or paused_seen then return end
  paused_seen = true
  log:write("P;", frame(), ";1\n")
end, 0x020E7C3C, "PhasePause")

event.on_bus_exec(function()
  if scene == nil then return end
  log:write("E;", frame(), ";", reg(0), "\n")
end, 0x02099E18, "MenuSe")

event.on_bus_exec(function()
  if scene == nil then return end
  log:write("Z;", frame(), ";", reg(1), "\n")
end, 0x02035650, "StageSe")

-- L'effet de fond du plan 3 de l'écran du haut (g_bgEffect 0x020C80D0 + 3 × 0x38) : actif,
-- état, compteur ; et chaque pas de l'effet (BgEffectStep, r0 = pas, r1 = écran).
local EFFECT = 0x020C80D0 + 3 * 0x38
event.on_bus_exec(function()
  if scene == nil or hud == nil then return end
  log:write("B;", frame(), ";", reg(0), ";", reg(1), "\n")
end, 0x0203B03C, "BgEffectStep")

local last = nil
local function watch()
  if hud == nil then return end
  local p = memory.read_s32_le(phase_at, BUS)
  local fields = {
    p,
    memory.read_s32_le(bout + 0x30, BUS),
    memory.read_s32_le(hud + 0x368, BUS),
    memory.read_s32_le(hud + 0x36C, BUS),
    memory.read_s32_le(hud + 0x370, BUS),
    memory.read_s32_le(hud + 0x374, BUS),
    memory.read_s32_le(hud + 0x594, BUS),
    memory.read_s32_le(EFFECT, BUS),
    memory.read_s32_le(EFFECT + 4, BUS),
    memory.read_s32_le(EFFECT + 8, BUS),
  }
  local line = table.concat(fields, ";")
  if line ~= last then
    log:write("M;", frame(), ";", line, "\n")
    last = line
  end
  return p
end

local function step(keys, shoot)
  joypad.set(keys)
  emu.frameadvance()
  local p = watch()
  if shoot then
    local file = DIR .. scene .. "_" .. frame() .. ".png"
    client.screenshot(file)
    log:write("S;", frame(), ";", file, "\n")
  end
  return p
end

local function press(key)
  log:write("K;", frame(), ";", key, "\n")
  for _ = 1, HOLD do step({ [key] = true }, true) end
end

for _, s in ipairs(SCENES) do
  local name, state, gestures, tail = s[1], s[2], s[3], s[4]
  assert(savestate.load(state, true), "sauvegarde d'état introuvable : " .. state)
  scene, hud, phase_at, bout, paused_seen, last = name, nil, nil, nil, false, nil
  FILM_SCENE = name
  log:write("#;scène;", name, ";", frame(), "\n")
  -- On attend la phase 5 (le combat ; Start n'est lu qu'en phases 2 et 5). Au menu du garage
  -- (entraînement), R ouvre l'arène de test.
  local ready = false
  for c = 1, 3000 do
    local keys = (state == TRAINING and c >= 150 and c < 180) and { R = true } or {}
    if step(keys, false) == 5 then ready = true break end
  end
  assert(ready, "phase 5 jamais atteinte : " .. name)
  for _ = 1, WAIT do step({}, false) end
  for _ = 1, 10 do step({}, true) end
  press("Start")
  for _, g in ipairs(gestures) do
    for _ = 1, g[1] do step({}, true) end
    press(g[2])
  end
  for _ = 1, tail do step({}, true) end
  log:write("#;fin;", name, ";", frame(), "\n")
end
scene = nil
FILM_SCENE = nil
log:close()
client.exit()
