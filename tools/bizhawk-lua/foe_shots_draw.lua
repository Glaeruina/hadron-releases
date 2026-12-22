-- Intermède « l'IA adverse au banc d'essai », clôture : ce que la puce 3D dessine des tirs de
-- l'adversaire (balles, bombe, pods, explosions, lueurs de charge). ROM USA. Lancé par l'assistant.
--
-- Image : on rejoue un vrai combat contre l'IA du jeu, exactement comme ai_launch.lua avec
-- HADRON_COMBAT=1 et HADRON_FOE (même sauvegarde, mêmes touches, l'adversaire entier échangé),
-- et aux images choisies par le test (crates/hadron-client/tests/foe_shots.rs, mode
-- FOE_SHOTS_PICK=1 : des tours où l'adversaire a un tir à l'écran), on arrête l'émulateur :
-- gpu3d_read.py (mode serveur) recopie ce que la puce va dessiner ; à l'image suivante, on
-- photographie l'écran.
--
-- Variables : HADRON_FOE=<fiche commander> (cmd025, sub116), HADRON_ARENA=<son arène>
-- (stage001, stage023).
-- Entrée : traces/foe_shots/<fiche>_frames.txt (une image par ligne : relevé à la fin de
-- l'image N).
-- Sortie : traces/foe_shots/<fiche>.log
--   #;vérification;N                    premier appel de Python (en-tête de la puce)
--   #;relevé;N;N+1 puis les lignes de Python (F, L, Y, W : gpu3d_read.py, mode dump)
--   S;image;fichier                      capture (deux écrans), image N + 1
-- Captures : traces/foe_shots/<fiche>_<image>.png ; erreurs de Python :
-- traces/foe_shots/<fiche>.err (vide si tout va bien).
-- Film de launch_film.lua : traces/launch_film_<arène>_foe_shots_<fiche>.log, à comparer ligne
-- à ligne au film de référence traces/launch_film_<arène>_ai_combat_foe_<fiche>.log (le relevé
-- ne doit rien changer au combat).
-- Le dossier traces/foe_shots/ doit exister.
-- Lancement (par l'assistant, après python -I tools/bizhawk-lua/check.py) :
--   HADRON_FOE=sub116 HADRON_ARENA=stage023 "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/foe_shots_draw.lua" "C:/hadron/rom/cra-usa.nds"

local foe = assert(os.getenv("HADRON_FOE"), "HADRON_FOE manque")
local arena = assert(os.getenv("HADRON_ARENA"), "HADRON_ARENA manque")
local DIR = "C:/hadron/traces/foe_shots/"
local LOG = DIR .. foe .. ".log"
local ERR = DIR .. foe .. ".err"

GPU3D_SERVER = "C:/hadron/traces/bizhawk/gpu3d"
dofile("C:/hadron/tools/bizhawk-lua/gpu3d.lua")

local function write(...)
  local f = assert(io.open(LOG, "a"))
  f:write(table.concat({ ... }, ";"), "\n")
  f:close()
end
do
  local f = assert(io.open(LOG, "w"))
  f:close()
end

-- Les images à relever, choisies par le test.
local probe_at, shot_at = {}, {}
do
  local f = assert(io.open(DIR .. foe .. "_frames.txt", "r"), "liste des images absente")
  for line in f:lines() do
    local n = tonumber(line)
    if n then probe_at[n] = true end
  end
  f:close()
end

local checked = false
event.onframeend(function()
  local n = emu.framecount()
  if not checked then
    checked = true
    write("#", "vérification", n)
    if not gpu3d_read("head", LOG, n, ERR) then write("#", "erreur Python", n) end
  end
  if probe_at[n] then
    probe_at[n] = nil
    write("#", "relevé", n, n + 1)
    if not gpu3d_read("dump", LOG, n, ERR) then write("#", "erreur Python", n) end
    shot_at[n + 1] = true
  end
  if shot_at[n] then
    shot_at[n] = nil
    local file = DIR .. foe .. "_" .. n .. ".png"
    client.screenshot(file)
    write("S", n, file)
  end
end)

-- Les réglages d'ai_launch.lua avec HADRON_COMBAT=1 et HADRON_FOE, sous un autre nom de film.
LAUNCH_FILM_AI = true
LAUNCH_FILM_GUN = true
LAUNCH_FILM_POD = true
LAUNCH_FILM_ARENAS = { arena }
LAUNCH_FILM_SCENES = { "combat" }
LAUNCH_FILM_FOE = foe
LAUNCH_FILM_SUFFIX = "_foe_shots_" .. foe
LAUNCH_FILM_WATCH_POD = false
dofile("C:/hadron/tools/bizhawk-lua/launch_film.lua")
