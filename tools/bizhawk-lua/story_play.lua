-- Phase 12, étape 12.4 (EXP-073) : l'assistant joue l'histoire lui-même, segment par segment (choix
-- du développeur, 2026-12-04 : pas de séance jouée par lui). ROM USA. Lancé par l'assistant avec une
-- configuration à part (mkconfig.py <dossier> empty : sauvegarde vide = partie neuve, aucune
-- commande du PC).
--
-- Image : un pilote à qui l'on donne une liste d'ordres (« appuie sur A », « marche jusque-là »,
-- « fais défiler les répliques »). Il les joue depuis l'allumage ou depuis l'état rangé par le
-- segment d'avant, photographie l'écran, range l'état de la fin, et note chaque touche vraiment
-- appuyée : le fichier .keys rejoue le segment à l'identique avec screens.lua.
--
-- Variables d'environnement :
--   HADRON_OUT     le dossier du segment, terminé par « / » (il doit exister) ;
--   HADRON_ORDERS  le fichier des ordres, un par ligne (« # » : commentaire) :
--     keys N T     tenir les touches T (« A », « A,Up », « Touch@x@y », « - » : rien) N images
--     mash N       N images : A appuyé 2 images sur 16 (les répliques défilent)
--     free N       avancer (advance : A aux répliques, Start à l'écran d'avant-combat, A et B
--                  au combat) jusqu'au héros libre 40 images de suite ; au plus N images
--     walk X Y N   le héros marche vers le pixel (X, Y) (ses pieds), au plus N images ; s'arrête
--                  si le directeur quitte l'état 0 (scène, changement de carte)
--     actors       note les personnages présents (A;image;n°;nom;x;y)
--     talk NOM [côté] [N]   se placer à côté de NOM (ou « #n° » du tableau, s'il y a des homonymes ;
--                  « down », « up », « left », « right » ;
--                  sans côté : le premier atteignable), se tourner vers lui, A
--     exit K N     le héros sort par le passage n° K de la carte (hadron maps), au plus N images
--     fight N      comme free (l'adversaire d'un combat est toujours à 1 PV)
--     ready N      comme free, mais s'arrête quand l'écran d'avant-combat attend une touche
--     until S N    comme free, mais s'arrête quand l'état du jeu 0x020CEC0C vaut S (« 0xE » :
--                  un film), et pas au héros libre
--     shot NOM     une capture (NOM.png)
--   HADRON_EVERY   facultatif : une capture toutes les N images (défaut 0 : aucune).
--   HADRON_STATE_EVERY facultatif : une sauvegarde d'état toutes les N images (state_<image>.State) :
--                  les points de départ des relevés en morceaux parallèles (story_releve.sh).
--
-- Sortie : <OUT>play.keys (format de screens.lua, images comptées depuis 1), <OUT>end.State,
-- <OUT>end.png, <OUT>play.log :
--   O;image;ordre                 chaque ordre commencé
--   S;image;jour;carte;état;x;y;v6,v7,v8,v9;état du jeu   l'état toutes les 32 images et à la fin de chaque ordre
--   W;image;raison                la fin d'une marche (arrivé, bloqué, scène, temps)
--   #;fin;images

local BUS = "ARM9 System Bus"
local OUT = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local ORDERS = assert(os.getenv("HADRON_ORDERS"), "HADRON_ORDERS absente")
local EVERY = tonumber(os.getenv("HADRON_EVERY") or "0")
local STATE_EVERY = tonumber(os.getenv("HADRON_STATE_EVERY") or "0")

local log = assert(io.open(OUT .. "play.log", "w"), "dossier de sortie absent : " .. OUT)
local keys = assert(io.open(OUT .. "play.keys", "w"))
local function w(...) log:write(table.concat({ ... }, ";"), "\n"); log:flush() end

local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end

-- Le directeur de la carte, ou nil hors de l'aventure (pointeur hors de la mémoire principale).
local function director()
  local d = u32(0x02167190)
  if d < 0x02000000 or d >= 0x02400000 then return nil end
  return d
end
local function state()
  local d = director()
  return d and s32(d + 0x1CC) or -1
end
-- Les pieds du héros en pixels (AdvActor + 0x68, + 0x6C, fx32).
local function hero()
  local d = director()
  if not d then return nil end
  local p = d + 0x4C88 + memory.read_u8(d + 0x2D0, BUS) * 0x1F0
  return s32(p + 0x68) // 4096, s32(p + 0x6C) // 4096
end
local function map()
  local m = u32(0x021671F4)
  if m < 0x02000000 or m >= 0x02400000 then return -1 end
  return u32(m)
end

-- Le héros libre sur une carte : le directeur à l'état 0, une carte de la table (0 à 180) et le
-- héros posé (pendant un chargement, la mémoire du directeur passe par des valeurs fausses).
local function free_now()
  local m = map()
  local x, y = hero()
  -- L'état du jeu à 0 : pendant la survie (0x30), la mémoire du directeur garde son dernier état.
  return state() == 0 and m >= 0 and m <= 180 and x ~= nil and (x ~= 0 or y ~= 0)
    and memory.read_u32_le(0x020CEC0C, BUS) == 0
end

local frame = 0
local last_text = nil
local function status()
  local x, y = hero()
  -- Les variables de partie 6 à 9 (le jour, puis l'avancée de l'histoire), 32 bits depuis
  -- 0x020CE40C (bloc de partie 0x020CB4E8 + 0x2F24, GameVarGet).
  local v = {}
  for n = 6, 9 do v[#v + 1] = s32(0x020CE40C + 4 * n) end
  w("S", frame, memory.read_u16_le(0x020D0828, BUS), map(), state(), x or "-", y or "-", table.concat(v, ","),
    u32(0x020CEC0C))
end

-- Une image jouée avec les touches `text` (« - » ou « » : rien).
local function step(text)
  if text == "-" then text = "" end
  frame = frame + 1
  if text ~= last_text then
    keys:write(frame, ";", text, "\n")
    last_text = text
  end
  local held, at = {}, nil
  for key in text:gmatch("[^,%s]+") do
    local tx, ty = key:match("^Touch@(%d+)@(%d+)$")
    if tx then
      held.Touch = true
      at = { tonumber(tx), tonumber(ty) }
    else
      held[key] = true
    end
  end
  joypad.set(held)
  if held.Touch then
    joypad.setanalog({ ["Touch X"] = at and at[1] or 128, ["Touch Y"] = at and at[2] or 96 })
  end
  emu.frameadvance()
  if frame % 32 == 0 then status() end
  if EVERY > 0 and frame % EVERY == 0 then client.screenshot(string.format("%s%06d.png", OUT, frame)) end
  if STATE_EVERY > 0 and frame % STATE_EVERY == 0 then savestate.save(string.format("%sstate_%05d.State", OUT, frame)) end
end

local function mash_key(k) return (k % 16 < 2) and "A" or "" end

-- Les combats d'histoire ne sont pas l'objet de ces relevés (choix du développeur, 2026-12-04) :
-- l'adversaire est mis à 1 PV comme dans npc_one_hp.lua (le second Robo de MatchStart, PV en
-- +0x34), le premier coup le met KO. Le film .keys ne rejoue ce combat qu'avec cette même aide.
local MATCH_START, ROBO_SIZE_AT, ROBO_SIZE = 0x020E747C, 0x020E78B0, 0x3ACC
-- L'aide n'est armée que par un BattleStart du script : l'état du jeu 0x020CEC0C passe de 0 à 1
-- pendant que la carte de l'aventure existe (le combat de démonstration de l'ouverture met aussi
-- l'état à 1, mais sans carte : il n'est pas touché, et le pilote n'y appuie sur rien).
local foe, matches, kos, match_frame, armed, last_code = nil, 0, 0, 0, false, 0
-- HADRON_ONE_HP (12.5, les missions), comme npc_one_hp.lua, qui rejoue le film avec la même aide :
-- « foe » (défaut) ; « ours » : nos PV à 1 et aucune touche pendant le combat (une défaite) ;
-- « keep » : nos PV gardés et aucune touche (la fin du temps). Hors « foe », le combat est fini
-- quand l'arbitre quitte la phase 5 (Fight + 0x945C).
-- M6-b (b2) : une liste, une aide par combat dans l'ordre des MatchStart (« foe,foe,none » : les
-- deux premiers à 1 PV, le troisième joué en entier) ; le dernier mot vaut pour les suivants.
-- npc_one_hp.lua lit la même liste.
local AIDS = {}
for a in (os.getenv("HADRON_ONE_HP") or "foe"):gmatch("[^,]+") do AIDS[#AIDS + 1] = a end
local AID = AIDS[1]
local kept, fought = nil, false
-- M6-b (b2) : le dernier combat fini par le KO de l'adversaire ; HADRON_RETRY=no ne presse B
-- qu'après une défaite (après une victoire, le panneau attend A : le pilote restait bloqué).
local won = false
-- L'image du dernier BattleStart du script (comparée à celle du dernier MatchStart).
local battle_frame = -1
-- Les boutons de TRY AGAIN? montrés depuis le dernier MatchStart (RetryShowButtons, 0x0200F088).
local retry_shown = false
event.on_bus_exec(function() retry_shown = true end, 0x0200F088, "RetryShowButtons")

-- La mission demandée (12.5, demande du développeur du 2026-12-07 : connaître la mission avant le
-- combat et jouer pour la réussir). À l'armement par le code 0x15, le groupe (0x021671DC) et le
-- rang (0x021671DD) retenus par SubjectBattle désignent une ligne de la table des sujets
-- (0x020BA1B4, 80 lignes de 0x1C : +0 groupe, +4 genre, +8 fiche, +0x10 titre) ; la fiche
-- perform/subject (lue dans la ROM extraite) donne la limite de temps (+0x20) et le combo
-- demandé (+0x24). Règle lue dans ComputeCombatRewards : un KO ne vaut victoire que si le plus
-- gros combo subi par l'adversaire (son objet combo, Robo + 0x39D0, record en +4 : au moins trois
-- coups de genres différents, à moins de 90 tours l'un de l'autre) atteint ce seuil, et si le
-- temps écoulé reste sous la limite. Le pilote laisse donc ses PV à l'adversaire tant que le
-- combo demandé n'est pas fait, puis le met à 1 PV (npc_one_hp.lua : HADRON_COMBO_GOAL).
local combo_goal, combo_done = 0, false
-- Les fins d'image depuis MatchStart où l'adversaire a plus de 1 PV, et le délai du filet
-- (HADRON_COMBO_FORCE, 2 400 par défaut : 80 s) ; mêmes comptes dans npc_one_hp.lua.
local since, FORCE_AFTER = 0, tonumber(os.getenv("HADRON_COMBO_FORCE") or "") or 2400
local function cstr(a)
  local t = {}
  for k = 0, 31 do
    local b = memory.read_u8(a + k, BUS)
    if b == 0 then break end
    t[#t + 1] = string.char(b)
  end
  return table.concat(t)
end
local function mission()
  local group, rank = memory.read_s8(0x021671DC, BUS), memory.read_s8(0x021671DD, BUS)
  local seen = 0
  for row = 0, 79 do
    local at = 0x020BA1B4 + 0x1C * row
    if memory.read_s32_le(at, BUS) == group then
      if seen == rank then
        local name, time, combo = cstr(memory.read_u32_le(at + 8, BUS)), -1, 0
        local f = io.open("C:/hadron/extracted/dsd/rom/files/perform/subject/" .. name .. ".bin", "rb")
        if f then
          local d = f:read("a")
          f:close()
          time, combo = string.unpack("<i4", d, 0x21), string.unpack("<i4", d, 0x25)
        end
        combo_goal, combo_done = math.max(combo, 0), false
        log:write(table.concat({ "MI", frame, group, rank + 1, memory.read_s32_le(at + 4, BUS), name,
          cstr(memory.read_u32_le(at + 0x10, BUS)), time, combo }, ";"), "\n")
        return
      end
      seen = seen + 1
    end
  end
end
event.on_bus_exec(function()
  if memory.read_u32_le(ROBO_SIZE_AT, BUS) ~= ROBO_SIZE then return end
  if not armed then
    log:write("M;", frame, ";démonstration\n")
    return
  end
  foe = emu.getregister("ARM9 r0") + ROBO_SIZE
  since = 0
  matches = matches + 1
  AID = AIDS[math.min(matches, #AIDS)]
  retry_shown = false
  match_frame = frame
  log:write("M;", frame, ";", string.format("%08X", foe), "\n")
end, MATCH_START, "MatchStart")
-- 12.5, le combat libre de la borne (StartRequest11, état du jeu 0x2F) : ses deux écrans, le choix
-- de l'arène (ArenaSelectStep, main 0x0201A1A4) et « FREE BATTLE » (son pas, ov003 0x0214D6D4),
-- se jouent par des ordres « keys » ; `advance` s'arrête dès que l'un d'eux tourne (à l'arrivée
-- depuis la carte, ou au retour d'un combat).
local FREE_STEP = 0x0214D6D4
local free_screen_frame = -100
event.on_bus_exec(function() free_screen_frame = frame end, 0x0201A1A4, "ArenaSelectStep")
event.on_bus_exec(function()
  -- La même adresse appartient à un autre overlay hors de la carte : « stmdb sp!, {r4, lr} ».
  if memory.read_u32_le(FREE_STEP, BUS) ~= 0xE92D4010 then return end
  free_screen_frame = frame
end, FREE_STEP, "FreeBattleStep")
-- M6-c0, lot d : l'écran Mission Battle de Notes (MissionCheckStep, ov003 0x02125AA0, état du jeu
-- 0x2D) : ses listes se jouent par des ordres « keys » ; la mission, par « free », qui s'arrête
-- quand l'écran revient.
local CHECK_STEP = 0x02125AA0
local check_frame = -100
event.on_bus_exec(function()
  -- La même adresse appartient à un autre overlay hors de la carte : « stmdb sp!, {r4-r8, lr} ».
  if memory.read_u32_le(CHECK_STEP, BUS) ~= 0xE92D41F0 then return end
  check_frame = frame
end, CHECK_STEP, "MissionCheckStep")
event.onframeend(function()
  local code = memory.read_u32_le(0x020CEC0C, BUS)
  if code == 0x2D then armed = true end
  if code ~= 0x2D and last_code == 0x2D then armed = false end
  -- 0x15 : le combat d'une mission (SubjectBattle mode 0, 12.5).
  if (code == 1 or code == 0x15) and last_code == 0 and director() and map() >= 0 and map() <= 180 then
    armed = true
    log:write("B;", frame, ";BattleStart\n")
    battle_frame = frame
    combo_goal = 0
    if code == 0x15 then mission() end
  end
  -- 12.5, l'arcade (ArcadeRun, état du jeu 0xC) : cinq combats de suite ; l'aide reste armée
  -- pendant tout le mode.
  if code == 0xC then
    if not armed and last_code ~= 0xC then log:write("B;", frame, ";ArcadeRun\n") end
    armed = true
  end
  -- 12.5, la survie (SurvivalBattle, état du jeu 0x30) : des combats de suite, comme l'arcade.
  if code == 0x30 then
    if not armed and last_code ~= 0x30 then log:write("B;", frame, ";SurvivalBattle\n") end
    armed = true
  end
  -- 12.5, le combat libre de la borne (StartRequest11, état du jeu 0x2F) : des combats de suite.
  if code == 0x2F then
    if not armed and last_code ~= 0x2F then log:write("B;", frame, ";StartRequest11\n") end
    armed = true
    -- Ce combat ne finit que par Quit du menu de pause (règles sys_free : KO interdit, pas de
    -- limite de temps) : un de ses écrans revenu, il est fini.
    if foe and frame - free_screen_frame < 2 then
      foe, kos, fought = nil, kos + 1, false
      log:write("K;", frame, ";quitté\n")
    end
  end
  -- La série quittée sans combat en cours (l'abandon à l'escalier) : l'aide n'attend plus rien.
  if code == 0 and (last_code == 0xC or last_code == 0x30 or last_code == 0x2F) then armed = false end
  -- Le combat libre quitté par Quit du menu de pause : la carte revient sans passer par ses
  -- écrans ; l'adversaire n'existe plus (sans cela, le filet du combo écrit dans sa mémoire rendue).
  if code == 0 and last_code == 0x2F and foe then
    foe, kos, fought = nil, kos + 1, false
    log:write("K;", frame, ";quitté vers la carte\n")
  end
  last_code = code
  if not foe then return end
  if AID ~= "foe" and AID ~= "none" then
    local me = foe - ROBO_SIZE
    local hp, phase = memory.read_s32_le(me + 0x34, BUS), memory.read_s32_le(me + 0x945C, BUS)
    if phase == 5 then
      fought = true
    elseif fought and (phase == 6 or phase == 7) then
      foe, kos, armed, kept, fought, won = nil, kos + 1, false, nil, false, false
      log:write("K;", frame, ";phase ", phase, "\n")
      return
    end
    if AID == "keep" then
      if kept == nil and hp > 0 then kept = hp end
      if kept and hp < kept then memory.write_s32_le(me + 0x34, kept, BUS) end
    elseif hp > 1 then
      memory.write_s32_le(me + 0x34, 1, BUS)
    end
    return
  end
  local hp = memory.read_s32_le(foe + 0x34, BUS)
  -- Le combat fini sans KO de l'adversaire (le temps écoulé, notre KO) : l'arbitre quitte la
  -- phase 5 (Fight + 0x945C).
  local phase = memory.read_s32_le(foe - ROBO_SIZE + 0x945C, BUS)
  if phase == 5 then fought = true end
  if hp <= 0 then
    foe, kos, armed, fought, won = nil, kos + 1, false, false, true
  -- (6 le KO, 7 le temps écoulé ; pas 0x12, le menu de pause : 12.5, M4.)
  elseif fought and (phase == 6 or phase == 7) then
    foe, kos, armed, fought, won = nil, kos + 1, false, false, false
    log:write("K;", frame, ";phase ", phase, "\n")
  elseif hp > 1 then
    since = since + 1
    local best = memory.read_s32_le(foe + 0x39D4, BUS)
    -- Le filet (accord du développeur, 2026-12-07) : le combo pas fait après FORCE_AFTER images
    -- de match, son record est écrit dans la mémoire du jeu (ligne CF).
    if best < combo_goal and since >= FORCE_AFTER then
      memory.write_s32_le(foe + 0x39D4, combo_goal, BUS)
      log:write("CF;", frame, ";", best, ";", hp, "\n")
      best = combo_goal
    end
    if best >= combo_goal then
      if combo_goal > 0 and not combo_done then
        combo_done = true
        log:write("CB;", frame, ";", best, ";", hp, "\n")
      end
      -- « none » (12.5, l'arcade) : le vrai combat, personne à 1 PV (le score en dépend).
      if AID == "foe" then memory.write_s32_le(foe + 0x34, 1, BUS) end
    end
  end
end)

-- Une touche de combat, `t` images après MatchStart (retours du développeur, 2026-12-04 : se
-- rapprocher de l'adversaire, ne pas sauter sur place, employer aussi bombes et pods).
-- Le lancement (phase de l'arbitre en Fight + 0x945C, Fight = notre Robo, kickoff.rs : 1 le
-- canon, 3 les dés, 4 un dé ouvert) : A toutes les 20 images. Le combat (phase 5) : jamais A (le
-- saut) ; la croix vers l'adversaire jusqu'au contact (positions des Robos en +0x70, +0x78, fx32 ;
-- droite = +x, bas = +z, vérifié par le carnet C), le tir B une image sur trois, une bombe R
-- toutes les 60 images, un pod L toutes les 90 (retours du développeur, 2026-12-04 : plus
-- agressif, sans petits sauts, tirer plus souvent).
local stuck, stuck_ref = false, nil
local function combat_key(t)
  if not foe then return "" end
  local me = foe - ROBO_SIZE
  if s32(me + 0x945C) ~= 5 then return (t % 20 < 2) and "A" or "" end
  if AID ~= "foe" and AID ~= "none" then return "" end
  local ox, oz = s32(me + 0x70) / 4096, s32(me + 0x78) / 4096
  local fx, fz = s32(foe + 0x70) / 4096, s32(foe + 0x78) / 4096
  local dx, dz = fx - ox, fz - oz
  -- Le carnet C : les positions, puis nos PV, ceux de l'adversaire et son objet combo (coups
  -- comptés, dégâts en cours, record).
  if t % 32 == 0 then
    w("C", frame, string.format("%.1f;%.1f;%.1f;%.1f", ox, oz, fx, fz), s32(me + 0x34), s32(foe + 0x34),
      memory.read_s16_le(foe + 0x39D2, BUS), s32(foe + 0x39E0), s32(foe + 0x39D4))
  end
  local keys = {}
  if combo_goal > 0 and not combo_done then
    -- Une mission à combo (12.5) : il faut au moins trois coups de genres différents enchaînés
    -- (1 la balle tirée au sol, 2 en l'air, 3 la bombe, 4 le pod), à moins de 90 tours l'un de
    -- l'autre, pour un total d'au moins `combo_goal` dégâts. Un Robo qui tire au sol n'avance
    -- plus : on s'approche d'abord sans tirer (un saut si on reste bloqué, un pod de loin), puis
    -- on alterne tirs au sol, saut et tirs en l'air, bombe, pod.
    if t % 30 == 0 then
      local moved = stuck_ref and math.abs(ox - stuck_ref[1]) + math.abs(oz - stuck_ref[2]) or 99
      stuck, stuck_ref = moved < 2, { ox, oz }
    end
    if math.abs(dx) > 6 then keys[#keys + 1] = dx > 0 and "Right" or "Left" end
    if math.abs(dz) > 6 then keys[#keys + 1] = dz > 0 and "Down" or "Up" end
    if dx * dx + dz * dz > 35 * 35 then
      if stuck and t % 30 < 12 then keys[#keys + 1] = "A" end
      if t % 90 == 45 then keys[#keys + 1] = "L" end
    else
      local c = t % 72
      if c < 24 or (c >= 30 and c < 54) then
        if c % 3 == 0 then keys[#keys + 1] = "B" end
      elseif c < 30 then keys[#keys + 1] = "A"
      elseif c == 56 then keys[#keys + 1] = "R"
      elseif c == 64 then keys[#keys + 1] = "L" end
    end
    return table.concat(keys, ",")
  end
  -- M6-b (b2) : sans aide, la Fusion pure dès que notre jauge est pleine (Robo + 0x2C8 : état
  -- + 8, jauge + 0xC, maximum + 0x14, permise + 0x20) : un toucher neuf de 2 images toutes les
  -- 20 (SoulActivate ne lit que le stylet qui vient de toucher l'écran).
  local soul = me + 0x2C8
  -- HADRON_AIR_TOUCH=1 (M6-c0, lot c) : un corps qui vole (airdash de type 2) ne touche l'écran
  -- que pendant l'élan du vol (sous-état 7, S + 0x24 reprise, + 0x18 élan, + 0x26 supplément),
  -- sans armes ; puis il fuit, sans tirer, tant que l'adversaire est en Fusion.
  if AID == "none" and os.getenv("HADRON_AIR_TOUCH") == "1" then
    local ready = s32(soul + 0x20) ~= 0 and s32(soul + 8) == 0 and s32(soul + 0xC) >= s32(soul + 0x14)
    if ready and memory.read_s8(me + 0x04, BUS) == 7 and memory.read_s16_le(me + 0x24, BUS) < 1
        and memory.read_u16_le(me + 0x18, BUS) > 0 and memory.read_s16_le(me + 0x26, BUS) <= 0 then
      w("VT", frame, s32(soul + 0xC))
      return "Touch@128@96"
    end
    if ready or s32(foe + 0x2C8 + 8) ~= 0 then
      if math.abs(dx) > math.abs(dz) then keys[#keys + 1] = dx > 0 and "Left" or "Right"
      else keys[#keys + 1] = dz > 0 and "Up" or "Down" end
      -- A toutes les 14 images : le saut, puis l'airdash en l'air (le vol).
      if t % 14 < 4 then keys[#keys + 1] = "A" end
      return table.concat(keys, ",")
    end
  end
  if AID == "none" and s32(soul + 0x20) ~= 0 and s32(soul + 8) == 0
      and s32(soul + 0xC) >= s32(soul + 0x14) and t % 20 < 2 then
    return "Touch@128@96"
  end
  if dx * dx + dz * dz > 8 * 8 then
    if math.abs(dx) > math.abs(dz) then keys[#keys + 1] = dx > 0 and "Right" or "Left"
    else keys[#keys + 1] = dz > 0 and "Down" or "Up" end
  end
  if t % 60 == 30 then keys[#keys + 1] = "R"
  elseif t % 90 == 45 then keys[#keys + 1] = "L"
  elseif t % 3 == 0 then keys[#keys + 1] = "B" end
  return table.concat(keys, ",")
end

-- L'écran d'avant-combat (entrée de ReadyScreenStep, 0x0201D140, r0 = l'écran : +8 = 1 quand il
-- attend une touche, +0x14 son état, 8 = la question « Quit the battle? », EXP-070) : le jeu y
-- revient après une mission perdue (12.5).
local ready, ready_frame = nil, -100
local END_WAIT = tonumber(os.getenv("HADRON_END_WAIT") or "0")
-- La fin du dernier combat (l'arcade : HADRON_END_WAIT compté depuis chaque fin).
local seen_kos, ko_frame = 0, -100000
event.on_bus_exec(function()
  ready, ready_frame = emu.getregister("ARM9 r0"), frame
end, 0x0201D140, "ReadyScreenStep")

-- Avancer jusqu'au héros libre (40 images de suite) ou au bout de `limit` images, en appuyant
-- seulement là où il le faut (retours du développeur, 2026-12-04 : A tout le temps ouvre le
-- Garage depuis l'écran d'avant-combat) :
--   sur la carte (état du jeu 0x020CEC0C = 0), une scène en cours : A (les répliques) ;
--   l'aide armée (BattleStart : l'écran d'avant-combat) avant MatchStart : Start (Battle) ;
--   pendant le combat : combat_key (jamais Start : la pause) ;
--   après le KO : A (les écrans de fin) ;
--   ailleurs (films, gestes au stylet) : rien.
-- `to_ready` (ordre « ready », 12.5, M4) : s'arrêter dès que l'écran d'avant-combat attend une
-- touche, sans y appuyer sur Start (les ordres « keys » qui suivent y jouent à la main).
-- 12.5, la survie : l'écran de l'escalier entre deux combats (son pas de chaque tour, ov003
-- 0x02154400, r0 = l'écran V : +4 = 1 quand il attend une touche, +0x10 son état, 0 le menu,
-- 1 la question de l'abandon ; le curseur part sur le bouton n° 1 : A lance le combat suivant,
-- B ouvre la question, où A abandonne). HADRON_SURVIVE_WINS : le nombre de combats finis après
-- lequel le pilote abandonne (3 par défaut ; 0 : tout de suite).
local STAIRS_STEP = 0x02154400
local stairs, stairs_frame = nil, -100
local SURVIVE_WINS = tonumber(os.getenv("HADRON_SURVIVE_WINS") or "") or 3
event.on_bus_exec(function()
  -- La même adresse appartient à un autre overlay hors de la carte : « stmdb sp!, {r4, lr} ».
  if memory.read_u32_le(STAIRS_STEP, BUS) ~= 0xE92D4010 then return end
  stairs, stairs_frame = emu.getregister("ARM9 r0"), frame
end, STAIRS_STEP, "StairsStep")

-- `want` (ordre « until », 12.6, les films) : s'arrêter dès que l'état du jeu vaut `want`, sans
-- s'arrêter au héros libre (un geste au stylet suit, au début du film).
local function advance(limit, to_ready, want)
  local calm, m0, k0, ko_at = 0, matches, kos, nil
  -- Parti d'un écran du combat libre (après ses ordres « keys ») : seul son retour, après un
  -- combat, arrête.
  local from_free_screen = frame - free_screen_frame < 4
  -- Repris en plein combat (12.5, M4 : après des « keys » dans le menu de pause) : ce combat compte.
  if foe then m0 = m0 - 1 end
  for k = 0, limit - 1 do
    if free_now() then calm = calm + 1 else calm = 0 end
    if want then
      if u32(0x020CEC0C) == want then return end
    elseif calm >= 40 then return end
    local on_ready = to_ready and frame - ready_frame < 4
    if on_ready and s32(ready + 8) == 1 then return end
    if kos > k0 and not ko_at then ko_at = k end
    local code, key = u32(0x020CEC0C), ""
    if kos ~= seen_kos then seen_kos, ko_frame = kos, frame end
    if calm > 0 then key = ""
    elseif code == 0x30 and not foe and frame - stairs_frame < 4 then
      -- 12.5, la survie, l'écran de l'escalier : A (le combat suivant) ; les combats voulus
      -- finis : seulement B au menu puis A à la question, et rien pendant ses transitions.
      if kos - k0 < SURVIVE_WINS then key = mash_key(k)
      elseif s32(stairs + 4) ~= 0 and k % 16 < 2 then key = (s32(stairs + 0x10) == 0) and "B" or "A"
      end
    elseif code == 0x2F then
      -- 12.5, le combat libre de la borne : le combat ; après lui, A (la scène de fin) ; un de
      -- ses écrans qui tourne arrête (voir free_screen_frame).
      local on_screen = frame - free_screen_frame < 4
      if foe then key = combat_key(frame - match_frame)
      elseif on_screen and (kos > k0 or not from_free_screen) then return
      elseif kos > k0 and frame - ko_frame >= END_WAIT then key = mash_key(k)
      end
    elseif code == 0x13 then
      -- 12.6, le générique (EndingCreditsRun) : A de temps en temps ; il n'agit qu'à l'écran
      -- « END » (commande 6 : attendre A), le générique n'étant pas sautable depuis l'histoire.
      key = mash_key(k)
    elseif code == 0x2D then
      -- M6-c0, lot d : la mission choisie dans Notes. L'écran des missions revenu : fini.
      if k > 60 and frame - check_frame < 4 then return end
      if foe then key = combat_key(frame - match_frame)
      elseif frame - ready_frame < 4 and s32(ready + 8) == 1 then
        if matches == m0 then key = (k % 30 < 2) and "Start" or ""
        elseif k % 16 < 2 then key = (s32(ready + 0x14) == 8) and "A" or "B" end
      elseif matches > m0 and frame - ko_frame >= END_WAIT then key = mash_key(k)
      end
    elseif code == 0xC or code == 0x30 then
      -- 12.5, l'arcade : cinq combats de suite. Le combat en cours (foe posé par MatchStart,
      -- effacé au KO) ; l'écran d'avant-combat qui attend : Start (Battle) ; ailleurs A (le choix
      -- du parcours et son « OK? Yes », les panneaux), sauf pendant HADRON_END_WAIT images après
      -- la fin d'un combat.
      if foe then key = combat_key(frame - match_frame)
      elseif frame - ready_frame < 4 and s32(ready + 8) == 1 then key = (k % 30 < 2) and "Start" or ""
      elseif frame - ko_frame >= END_WAIT then key = mash_key(k)
      end
    elseif matches > m0 and (kos == k0 or foe) then
      -- (M6-b, b2 : ou un combat en cours, foe posé par MatchStart et effacé au KO : un second
      -- combat dans le même ordre, cmd118 après cmd099.)
      key = combat_key(frame - match_frame)
    elseif matches > m0 and armed and battle_frame > match_frame then
      -- M6-b (b2) : un nouveau combat demandé par le script après un combat de cet ordre (le
      -- jour 18 : cmd118 après cmd099 perdu) : comme avant le premier, Start à l'écran.
      key = (k % 30 < 2 and not on_ready) and "Start" or ""
    elseif matches > m0 and frame - ready_frame < 4 then
      -- Une mission perdue revient à l'écran d'avant-combat : on le quitte (B, puis A : Yes).
      if s32(ready + 8) == 1 and k % 16 < 2 then key = (s32(ready + 0x14) == 8) and "A" or "B" end
    elseif matches > m0 and os.getenv("HADRON_RETRY") == "no" and not won and code ~= 0 then
      -- HADRON_RETRY=no (12.5) : après une mission perdue, B au lieu de A : TRY AGAIN? No
      -- (RetryInput : B force No) ; la carte revenue, A reprend. M6-b (b2) : après une défaite
      -- de l'histoire, le panneau attend d'abord A ; B seulement une fois les boutons de la
      -- question montrés (RetryShowButtons, depuis le dernier MatchStart).
      key = (k % 16 < 2) and (retry_shown and "B" or "A") or ""
    -- HADRON_END_WAIT=N (12.5, M4) : aucune touche pendant N images après la fin du combat (le
    -- panneau de fin se déroule en entier au lieu d'être sauté par A).
    elseif matches > m0 then key = (k - (ko_at or k) >= END_WAIT) and mash_key(k) or ""
    elseif armed then key = (k % 30 < 2 and not on_ready) and "Start" or ""
    elseif code == 0 and director() and map() >= 0 and map() <= 180 then key = mash_key(k)
    end
    step(key)
  end
  w("W", frame, "avancer : temps")
end

-- Les personnages présents (AdvActor + 0x61) : n° du tableau, nom (+4), pieds (x, y).
local function actors()
  local d = director()
  local list = {}
  if not d then return list end
  for n = 0, 59 do
    local p = d + 0x4C88 + n * 0x1F0
    if memory.read_u8(p + 0x61, BUS) ~= 0 then
      local t = {}
      for k = 0, 15 do
        local c = memory.read_u8(p + 4 + k, BUS)
        if c == 0 then break end
        t[#t + 1] = string.char(c)
      end
      list[#list + 1] = { n = n, name = table.concat(t), x = s32(p + 0x68) // 4096, y = s32(p + 0x6C) // 4096 }
    end
  end
  return list
end

-- La grille des murs de la carte en cours : traces/story/grids/<fichier>.txt (hadron maps
-- --grid), lue une fois par carte ; walls[y][x] vrai pour un mur (cases de 8 px, 0 à 63).
local GRIDS = "C:/hadron/traces/story/grids/"
local grid_cache = {}
local function walls()
  local m = map()
  if grid_cache[m] then return grid_cache[m] end
  local name, a = {}, u32(0x02162AA8 + m * 0x18 + 8)
  for k = 0, 31 do
    local c = memory.read_u8(a + k, BUS)
    if c == 0 then break end
    name[#name + 1] = string.char(c)
  end
  local f = io.open(GRIDS .. table.concat(name) .. ".txt")
  if not f then return nil end
  local g = {}
  for line in f:lines() do
    local y, cells = line:match("^%s*(%d+) ([#%.%+]+)$")
    if y then
      local row = {}
      for x = 1, #cells do row[x - 1] = cells:sub(x, x) == "#" end
      g[tonumber(y) // 8] = row
    end
  end
  f:close()
  grid_cache[m] = g
  return g
end

-- Les pieds en case (cx, cy) laissent-ils la boîte du héros (16 × 16 au-dessus des pieds, de
-- x − 8 à x + 8 : cases cx − 1, cx et cy − 2, cy − 1) hors des murs ?
local function fits(g, cx, cy)
  for y = cy - 2, cy - 1 do
    for x = cx - 1, cx do
      if x < 0 or x > 63 or y < 0 or y > 63 or g[y] == nil or g[y][x] then return false end
    end
  end
  return true
end

-- La grille avec les boîtes des autres personnages présents en murs (mêmes boîtes que le héros :
-- 16 × 16 au-dessus des pieds).
local function with_actors(g)
  local copy = {}
  for y, row in pairs(g) do
    local r = {}
    for x, v in pairs(row) do r[x] = v end
    copy[y] = r
  end
  for _, a in ipairs(actors()) do
    if a.n ~= 0 then
      for y = a.y // 8 - 2, (a.y - 1) // 8 do
        for x = (a.x - 8) // 8, (a.x + 7) // 8 do
          if copy[y] and x >= 0 and x <= 63 then copy[y][x] = true end
        end
      end
    end
  end
  return copy
end

-- Le chemin le plus court (en largeur) des pieds en case (sx, sy) vers (tx, ty), sur la grille
-- des murs seule (les personnages n'y sont pas) : la liste des cases, ou nil.
local function path(g, sx, sy, tx, ty)
  local key = function(x, y) return y * 64 + x end
  local from = { [key(sx, sy)] = -1 }
  local queue, head = { { sx, sy } }, 1
  while queue[head] do
    local x, y = queue[head][1], queue[head][2]
    head = head + 1
    if x == tx and y == ty then
      local list, k = {}, key(x, y)
      while k ~= -1 do
        table.insert(list, 1, { k % 64, k // 64 })
        k = from[k]
      end
      return list
    end
    for _, d in ipairs({ { 1, 0 }, { -1, 0 }, { 0, 1 }, { 0, -1 } }) do
      local nx, ny = x + d[1], y + d[2]
      if from[key(nx, ny)] == nil and fits(g, nx, ny) then
        from[key(nx, ny)] = key(x, y)
        queue[#queue + 1] = { nx, ny }
      end
    end
  end
  return nil
end

-- Suivre un chemin de cases : à chaque image, la touche vers la prochaine case non atteinte.
-- Rend vrai à l'arrivée, faux si une scène part, si le héros reste bloqué (un personnage sur
-- le chemin) ou au bout de `limit` images.
local function follow(list, limit)
  local i, still, last_x, last_y = 2, 0, nil, nil
  for _ = 1, limit do
    if state() ~= 0 then w("W", frame, "scène", state()) return false end
    local x, y = hero()
    if not x then return false end
    while list[i] and x == list[i][1] * 8 and y == list[i][2] * 8 do i = i + 1 end
    if not list[i] then step("") w("W", frame, "arrivé", x, y) return true end
    if x == last_x and y == last_y then still = still + 1 else still = 0 end
    last_x, last_y = x, y
    if still >= 30 then w("W", frame, "bloqué", x, y) return false end
    local nx, ny = list[i][1] * 8, list[i][2] * 8
    if nx > x then step("Right") elseif nx < x then step("Left")
    elseif ny > y then step("Down") else step("Up") end
  end
  w("W", frame, "temps")
  return false
end

-- `y_first` : s'aligner d'abord en y (un passage à gauche ou à droite), sinon en x. Par la
-- grille quand un chemin existe ; sinon, ou bloqué en route, tout droit avec des détours.
local function walk(tx, ty, limit, y_first)
  local g = walls()
  local x, y = hero()
  if g and x then
    -- D'abord autour des personnages, puis sur les murs seuls (un passant qui bouge).
    local list = path(with_actors(g), x // 8, y // 8, tx // 8, ty // 8)
      or path(g, x // 8, y // 8, tx // 8, ty // 8)
    if list then
      w("W", frame, "chemin", #list)
      if follow(list, limit) or state() ~= 0 then return end
    else
      w("W", frame, "aucun chemin")
    end
  end
  -- Le repli tout droit, borné : un blocage ne coûte pas tout le délai.
  local still, last_x, last_y, detour = 0, nil, nil, 0
  for k = 1, math.min(limit, 150) do
    if state() ~= 0 then w("W", frame, "scène", state()) return end
    local x, y = hero()
    if not x then w("W", frame, "hors carte") return end
    local dx, dy = tx - x, ty - y
    if math.abs(dx) < 4 and math.abs(dy) < 4 then
      step("") w("W", frame, "arrivé", x, y) return
    end
    if x == last_x and y == last_y then still = still + 1 else still = 0 end
    last_x, last_y = x, y
    -- Bloqué 12 images : l'autre axe 24 images (un détour simple autour d'un obstacle).
    if still >= 12 and detour == 0 then detour = 24 end
    local horizontal = math.abs(dx) >= 4
    if y_first and math.abs(dy) >= 4 then horizontal = false end
    if detour > 0 then
      detour = detour - 1
      horizontal = not horizontal
      if horizontal and math.abs(dx) < 4 then dx = (k // 48 % 2 == 0) and 8 or -8 end
      if not horizontal and math.abs(dy) < 4 then dy = (k // 48 % 2 == 0) and 8 or -8 end
    end
    if horizontal then step(dx > 0 and "Right" or "Left") else step(dy > 0 and "Down" or "Up") end
  end
  w("W", frame, "temps")
end

-- Parler au personnage NOM : se placer à côté de lui (`side` : « down », « up », « left »,
-- « right » ; sans côté, le premier qu'un chemin atteint, dans cet ordre), se tourner vers lui, A.
local SIDES = {
  down = { 0, 16, "Up" }, up = { 0, -16, "Down" }, left = { -16, 0, "Right" }, right = { 16, 0, "Left" },
}
local function talk(name, side, limit)
  for _, a in ipairs(actors()) do
    if a.name == name or "#" .. a.n == name then
      local choice = side and SIDES[side]
      if not choice then
        local g, x, y = walls(), hero()
        for _, s in ipairs({ "down", "left", "right", "up" }) do
          local o = SIDES[s]
          if g and x and path(with_actors(g), x // 8, y // 8, (a.x + o[1]) // 8, (a.y + o[2]) // 8) then
            choice = o
            w("W", frame, "côté", s)
            break
          end
        end
        choice = choice or SIDES.down
      end
      walk(a.x + choice[1], a.y + choice[2], limit, choice[1] ~= 0)
      for _ = 1, 4 do step(choice[3]) end
      for _ = 1, 6 do step("") end
      for _ = 1, 4 do step("A") end
      return
    end
  end
  w("W", frame, "personne", name)
end

-- Le passage n° k de la carte en cours (table 0x02162AA8, cases de 0x18 : +4 les passages, +0x10
-- leur nombre ; passage de 0x20 : +0x10 orientation × 16, +0x14 et +0x18 le coin en cases de
-- 8 px, +0x1C largeur × 16 + hauteur) : on y marche, puis au-delà dans son sens (0 bas, 1
-- gauche, 2 droite, 3 haut), jusqu'à ce que le directeur quitte l'état 0.
local function exit(k, limit)
  local e = 0x02162AA8 + map() * 0x18
  local p = u32(e + 4) + k * 0x20
  local facing = memory.read_s16_le(p + 0x10, BUS) >> 4
  local x, y = s32(p + 0x14) * 8, s32(p + 0x18) * 8
  local size = memory.read_u8(p + 0x1C, BUS)
  local wd, ht = (size >> 4) * 8, (size & 0xF) * 8
  local cx, cy = x + wd // 2, y + ht // 2
  -- D'abord les pieds au bord intérieur du passage (par la grille), puis la croix dans son sens
  -- jusqu'au départ (le directeur quitte l'état 0) ; le pas d'avant (tout droit) en dernier
  -- recours.
  local inner = { [0] = { cx, y }, [3] = { cx, y + ht + 8 }, [1] = { x + wd + 8, cy + 8 }, [2] = { x, cy + 8 } }
  local key = ({ [0] = "Down", [1] = "Left", [2] = "Right", [3] = "Up" })[facing]
  w("X", frame, k, facing, x, y, wd, ht)
  walk(inner[facing][1], inner[facing][2], limit, facing == 1 or facing == 2)
  for _ = 1, 90 do
    if state() ~= 0 then return end
    step(key)
  end
  local tx, ty = cx, cy
  if facing == 0 then ty = y + ht + 24 elseif facing == 3 then ty = y - 24
  elseif facing == 1 then tx = x - 24 else tx = x + wd + 24 end
  walk(tx, ty, limit, facing == 1 or facing == 2)
end

local function run()
  for line in io.lines(ORDERS) do
    local words = {}
    for word in line:gmatch("%S+") do words[#words + 1] = word end
    local op = words[1]
    if op and op:sub(1, 1) ~= "#" then
      w("O", frame, line)
      if op == "keys" then
        for _ = 1, tonumber(words[2]) do step(words[3] or "") end
      elseif op == "mash" then
        for k = 0, tonumber(words[2]) - 1 do step(mash_key(k)) end
      elseif op == "free" or op == "fight" then
        advance(tonumber(words[2] or "12000"))
      elseif op == "ready" then
        advance(tonumber(words[2] or "3000"), true)
      elseif op == "until" then
        advance(tonumber(words[3] or "12000"), false, tonumber(words[2]))
      elseif op == "walk" then
        walk(tonumber(words[2]), tonumber(words[3]), tonumber(words[4] or "600"))
      elseif op == "actors" then
        for _, a in ipairs(actors()) do w("A", frame, a.n, a.name, a.x, a.y) end
      elseif op == "talk" then
        talk(words[2], words[3], tonumber(words[4] or "600"))
      elseif op == "exit" then
        exit(tonumber(words[2]), tonumber(words[3] or "900"))
      elseif op == "shot" then
        client.screenshot(OUT .. words[2] .. ".png")
      else
        error("ordre inconnu : " .. line)
      end
      status()
    end
  end
end

local ok, err = pcall(run)
if not ok then w("#", "ERREUR", tostring(err)) end
status()
client.screenshot(OUT .. "end.png")
savestate.save(OUT .. "end.State")
w("#", "fin", frame)
log:close()
keys:close()
client.exit()
