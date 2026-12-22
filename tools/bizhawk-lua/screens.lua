-- Phase 11 : le juge par défaut des scènes hors combat (méthode de la Phase 11, PLAN.md).
-- ROM USA. Lancé par l'assistant.
--
-- Image : un appareil photo posé devant la DS. On rejoue une suite de touches depuis une
-- sauvegarde d'état, et on photographie les deux écrans aux images demandées. Le client
-- rejouera les mêmes touches et comparera ses images à ces photos.
--
-- Variables d'environnement (posées par la commande de lancement) :
--   HADRON_OUT     le dossier de sortie, terminé par « / » (il doit exister : Lua n'en crée pas) ;
--   HADRON_FRAMES  le nombre d'images à jouer (600 par défaut) ;
--   HADRON_KEYS    facultatif : un fichier de touches, une ligne « image;touches » par
--                  changement (« 120;Right », « 130;A,Up », « 140; » pour tout relâcher),
--                  même format que coverage.lua ; les lignes « # » sont des commentaires ;
--                  « Touch » pose le stylet au centre de l'écran du bas (128, 96),
--                  « Touch@x@y » en (x, y) ;
--   HADRON_EVERY   facultatif : une capture toutes les N images (défaut : 0, aucune) ;
--   HADRON_SHOTS   facultatif : des images précises, séparées par des virgules (« 1,60,61 ») ;
--   HADRON_SKIP_FIGHT facultatif : 1 = aucune capture pendant un combat (voir plus bas).
-- L'image 1 est la première image jouée après le chargement de la sauvegarde (--load-state,
-- donné à BizHawk, avant toute image).
--
-- Sortie : <HADRON_OUT><image>.png (256 × 384 : écran du haut puis du bas, tel que BizHawk le
-- montre à la fin de l'image ; pas d'espace entre les deux) et <HADRON_OUT>screens.log :
--   #;screens;images;sauvegarde de BizHawk (image de l'émulateur au départ)
--   K;image;touches        chaque changement de touches appliqué
--   P;image;fichier        chaque capture
--   #;fin;secondes
-- Lancement :
--   HADRON_OUT=C:/hadron/traces/map/explore/ HADRON_KEYS=... HADRON_SHOTS=...
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--load-state=C:/Emulators/BizHawk/NDS/State/explo-map.State"
--   "--lua=C:/hadron/tools/bizhawk-lua/screens.lua" "C:/hadron/rom/cra-usa.nds"

local out_dir = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local frames = tonumber(os.getenv("HADRON_FRAMES") or "600")
local every = tonumber(os.getenv("HADRON_EVERY") or "0")
local keys_path = os.getenv("HADRON_KEYS")

local shots = {}
for n in (os.getenv("HADRON_SHOTS") or ""):gmatch("%d+") do shots[tonumber(n)] = true end
-- EXP-073 : HADRON_FIRST, la première image jouée (un morceau d'un long film, repris d'une
-- sauvegarde d'état : les touches, captures et sauvegardes gardent les numéros du film) ;
-- HADRON_STATES, des images à la fin desquelles ranger une sauvegarde d'état (state_<image>.State).
local first = tonumber(os.getenv("HADRON_FIRST") or "1")
local states = {}
for n in (os.getenv("HADRON_STATES") or ""):gmatch("%d+") do states[tonumber(n)] = true end
-- HADRON_STATE_EVERY=N (2026-12-12) : une sauvegarde d'état environ toutes les N images, dans
-- HADRON_STATE_DIR (défaut : HADRON_OUT), pour reprendre un long film près d'une image étudiée.
-- Les règles de la reprise (story_releve.sh) : hors combat (l'aide à 1 PV s'arme à MatchStart),
-- aucune touche tenue à l'image suivante (BizHawk la joue sans touches au chargement) ; repris à
-- l'image + 2. <dossier>states.log : « image;combats déjà commencés » (npc_one_hp.lua).
local state_every = tonumber(os.getenv("HADRON_STATE_EVERY") or "0")
local state_dir = os.getenv("HADRON_STATE_DIR") or out_dir
-- HADRON_PEEK=adresse,première,dernière (2026-12-12, hexadécimal puis images du film) : le mot
-- de 32 bits à cette adresse, à chaque fin d'image de la plage (ligne Q;image;valeur en hexa).
local peek, peek_from, peek_to = (os.getenv("HADRON_PEEK") or ""):match("^(%x+),(%d+),(%d+)$")
peek, peek_from, peek_to = tonumber(peek or "", 16), tonumber(peek_from), tonumber(peek_to)
-- HADRON_PEEK_WORDS=n (2026-12-12) : n mots à la suite (séparés par des virgules ; 1 par défaut).
local peek_words = tonumber(os.getenv("HADRON_PEEK_WORDS") or "1")

local function read_keys(path)
  local changes = {}
  for line in io.lines(path) do
    local frame, list = line:match("^(%d+);(.*)$")
    if frame then
      local held, at = {}, nil
      for key in list:gmatch("[^,%s]+") do
        -- « Touch@x@y » : le stylet posé en (x, y) sur l'écran du bas.
        local tx, ty = key:match("^Touch@(%d+)@(%d+)$")
        if tx then
          held.Touch = true
          at = { tonumber(tx), tonumber(ty) }
        else
          held[key] = true
        end
      end
      changes[tonumber(frame)] = { held = held, text = list, at = at }
    end
  end
  return changes
end

-- HADRON_SKIP_FIGHT=1 (12.5, l'arcade ; demande du développeur du 2026-12-07) : aucune capture
-- pendant un combat, de MatchStart (r0 = notre Robo) jusqu'à ce que l'arbitre quitte la phase 5
-- (Robo + 0x945C : 6 le KO, 7 le temps écoulé). Le dessin des combats est déjà jugé ailleurs ; les
-- carnets restent, et les écrans de fin (KO, panneaux) gardent leurs captures.
local fight_robo, fight_seen = nil, false
local skip_fight = os.getenv("HADRON_SKIP_FIGHT") == "1"
if skip_fight or state_every > 0 then
  event.on_bus_exec(function()
    if memory.read_u32_le(0x020E78B0, "ARM9 System Bus") ~= 0x3ACC then return end
    fight_robo, fight_seen = emu.getregister("ARM9 r0"), false
  end, 0x020E747C, "ScreensSkipFightMatchStart")
end
local function in_fight()
  if not fight_robo then return false end
  local phase = memory.read_s32_le(fight_robo + 0x945C, "ARM9 System Bus")
  if phase == 5 then fight_seen = true end
  if fight_seen and phase ~= 5 and phase ~= 0x12 then fight_robo = nil return false end
  return true
end

local log = assert(io.open(out_dir .. "screens.log", "w"), "dossier de sortie absent : " .. out_dir)
local function w(...) log:write(table.concat({ ... }, ";"), "\n") end

local function run()
  local changes = keys_path and read_keys(keys_path) or {}
  w("#", "screens", frames, emu.framecount())
  local held, at = {}, nil
  -- Un morceau d'un long film (EXP-073) : il commence à l'image `first` du film, avec les touches
  -- tenues depuis le dernier changement d'avant.
  local last = 0
  for f in pairs(changes) do
    if f < first and f > last then last = f end
  end
  if changes[last] then held, at = changes[last].held, changes[last].at end
  local start = os.clock()
  local next_state = first + state_every
  for i = first, first + frames - 1 do
    local c = changes[i]
    if c then
      held, at = c.held, c.at
      w("K", i, c.text)
    end
    joypad.set(held) -- à reposer à chaque image : BizHawk relâche tout après chaque image
    -- « Touch » : le stylet posé au centre de l'écran du bas (comme fusion_lower.lua), ou là
    -- où « Touch@x@y » l'a demandé.
    if held.Touch then
      joypad.setanalog({ ["Touch X"] = at and at[1] or 128, ["Touch Y"] = at and at[2] or 96 })
    end
    emu.frameadvance()
    if peek and i >= peek_from and i <= peek_to then
      local words = {}
      for k = 0, peek_words - 1 do
        words[#words + 1] = string.format("%X", memory.read_u32_le(peek + 4 * k, "ARM9 System Bus"))
      end
      w("Q", i, table.concat(words, ","))
    end
    local fighting = in_fight()
    -- SHOT_GATE (facultatif, posé par un carnet chargé avant, ex. arcade_probe.lua) : rend vrai
    -- quand la capture vaut d'être prise.
    if (shots[i] or (every > 0 and i % every == 0)) and not (skip_fight and fighting) and (SHOT_GATE == nil or SHOT_GATE()) then
      local name = string.format("%05d.png", i)
      client.screenshot(out_dir .. name)
      w("P", i, name)
    end
    if states[i] then savestate.save(string.format("%sstate_%05d.State", out_dir, i)) end
    local next_held = changes[i + 1] and changes[i + 1].held or held
    if state_every > 0 and i >= next_state and not fighting and next(next_held) == nil then
      savestate.save(string.format("%sstate_%05d.State", state_dir, i))
      local f = assert(io.open(state_dir .. "states.log", "a"))
      f:write(i, ";", ONE_HP_MATCHES or 0, "\n")
      f:close()
      next_state = i + state_every
    end
  end
  w("#", "fin", string.format("%.2f", os.clock() - start))
end

local ok, err = pcall(run)
if not ok then w("#", "ERREUR", tostring(err)) end
log:close()
-- HADRON_WAV : un WAV est enregistré (--dump-length, --dump-close) ; c'est BizHawk qui se ferme
-- à la fin du vidage (client.exit() laisserait la fenêtre d'arrêt de l'enregistrement ouverte).
if not os.getenv("HADRON_WAV") then client.exit() end
