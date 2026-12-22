-- Phase 11, étape 11.4a : screens.lua, avec nos PV ramenés à 1 pendant le combat (défaite rapide,
-- comme --one-hp ours du client). ROM USA. Lancé par l'assistant.
--
-- Image : on joue le film comme screens.lua, mais dès que le combat commence, on vide en
-- douce la jauge de notre Robo jusqu'à 1 PV : le premier coup reçu le met KO.
--
-- Variables : celles de screens.lua ; HADRON_ONE_HP=foe : l'adversaire à 1 PV au lieu de nous
-- (12.2 d, EXP-071 : un combat qu'on traverse sans l'étudier ; le premier coup le met KO).
-- HADRON_ONE_HP=none : personne (EXP-073, c4 : le rêve joué jusqu'au bout de son temps).
-- HADRON_ONE_HP=keep : nos PV remis à leur valeur de départ à chaque fin d'image (EXP-073 : le
-- rêve tenu jusqu'à la fin de ses 30 s) ; une ligne H à la première remise.
-- Sortie : celles de screens.lua, plus <HADRON_OUT>one_hp.log :
--   M;image;robo           entrée de MatchStart (notre Robo, l'adresse la plus basse)
--   H;image;avant          première écriture de nos PV (valeur d'avant)
--   K;image;pv             KO de notre Robo : plus aucune écriture ensuite

local BUS = "ARM9 System Bus"
local MATCH_START, ROBO_SIZE_AT = 0x020E747C, 0x020E78B0 -- comme ai_probe.lua (overlay 2)
local ROBO_SIZE = 0x3ACC -- S₂ = S + 0x3ACC (liste de contrôle, point 2)

local out_dir = os.getenv("HADRON_OUT") or (assert(os.getenv("HADRON_COVERAGE"), "HADRON_OUT absente") .. "_")
local log = assert(io.open(out_dir .. "one_hp.log", "w"))
local ours, written, since = nil, false, 0

-- M6-b (b2) : HADRON_ONE_HP peut être une liste, une aide par combat dans l'ordre des MatchStart
-- (« foe,foe,none ») ; le dernier mot vaut pour les suivants. Même lecture que story_play.lua.
local AIDS = {}
for a in (os.getenv("HADRON_ONE_HP") or "me"):gmatch("[^,]+") do AIDS[#AIDS + 1] = a end
-- HADRON_ONE_HP_DONE (2026-12-12) : les combats déjà commencés avant une reprise depuis une
-- sauvegarde d'état ; ONE_HP_MATCHES, le compte, lu par screens.lua pour ses sauvegardes.
local aid, matches = AIDS[1], tonumber(os.getenv("HADRON_ONE_HP_DONE") or "0")
ONE_HP_MATCHES = matches
local foe_mode, goal, keep -- posés à chaque MatchStart d'après `aid`, plus bas

event.on_bus_exec(function()
  -- La même adresse peut appartenir à un autre overlay hors combat : on ne retient le Robo que
  -- si la taille lue est celle des Robos.
  if memory.read_u32_le(ROBO_SIZE_AT, BUS) ~= ROBO_SIZE then return end
  matches = matches + 1
  ONE_HP_MATCHES = matches
  aid = AIDS[math.min(matches, #AIDS)]
  foe_mode, keep = aid == "foe", aid == "keep"
  goal = foe_mode and tonumber(os.getenv("HADRON_COMBO_GOAL") or "") or 0
  if aid == "none" then
    ours = nil
    return
  end
  ours = emu.getregister("ARM9 r0")
  -- L'adversaire : le second Robo, juste après le nôtre.
  if foe_mode then ours = ours + ROBO_SIZE end
  since = 0
  log:write("M;", emu.framecount(), ";", string.format("%08X", ours), "\n")
  log:flush()
end, MATCH_START, "MatchStart")

-- HADRON_COMBO_GOAL (12.5, avec HADRON_ONE_HP=foe) : une mission à combo ; l'adversaire garde ses
-- PV tant que le plus gros combo qu'il a subi (Robo + 0x39D0, record en +4) est sous ce seuil,
-- comme le fait le pilote (story_play.lua, qui lit le seuil dans la fiche et le note : ligne MI).
-- Les fins d'image depuis MatchStart où la cible a plus de 1 PV, et le délai du filet
-- (HADRON_COMBO_FORCE, 2 400 par défaut), comme dans story_play.lua.
local FORCE_AFTER = tonumber(os.getenv("HADRON_COMBO_FORCE") or "") or 2400
local kept, fought = nil, false
event.onframeend(function()
  if not ours then return end
  local hp = memory.read_s32_le(ours + 0x34, BUS)
  if keep then
    -- Le combat fini (l'état du jeu n'est plus 1) : cette mémoire n'est plus un Robo.
    -- Une mission (état 0x15, 12.5) garde cet état pendant sa scène de fin : le combat y est
    -- fini quand l'arbitre quitte la phase 5 (Fight + 0x945C), comme pour le pilote.
    local code, phase = memory.read_s32_le(0x020CEC0C, BUS), memory.read_s32_le(ours + 0x945C, BUS)
    if phase == 5 then fought = true end
    if (code ~= 1 and code ~= 0x15) or (fought and (phase == 6 or phase == 7)) then
      ours, kept, fought = nil, nil, false
      return
    end
    -- Les PV de départ : la première valeur lue après MatchStart.
    if kept == nil and hp > 0 then kept = hp end
    if kept and hp < kept then
      memory.write_s32_le(ours + 0x34, kept, BUS)
      if not written then
        log:write("H;", emu.framecount(), ";", hp, "\n")
        log:flush()
        written = true
      end
    end
    return
  end
  if foe_mode and memory.read_s32_le(ours - ROBO_SIZE + 0x945C, BUS) == 5 then fought = true end
  -- KO : on n'écrit plus (après le combat, cette mémoire n'est plus un Robo).
  if hp <= 0 then
    fought = false
    log:write("K;", emu.framecount(), ";", hp, "\n")
    log:flush()
    ours = nil
  elseif foe_mode and fought and memory.read_s32_le(ours - ROBO_SIZE + 0x945C, BUS) ~= 5 then
    -- Le combat fini sans KO de l'adversaire (le temps écoulé, notre KO) : comme le pilote.
    ours, fought = nil, false
  elseif hp > 1 then
    since = since + 1
    local best = foe_mode and memory.read_s32_le(ours + 0x39D4, BUS) or 0
    -- Le filet du pilote : le combo pas fait après FORCE_AFTER images, son record est écrit.
    if best < goal and since >= FORCE_AFTER then
      memory.write_s32_le(ours + 0x39D4, goal, BUS)
      log:write("CF;", emu.framecount(), ";", best, ";", hp, "\n")
      best = goal
    end
    if best >= goal then
      memory.write_s32_le(ours + 0x34, 1, BUS)
      if not written then
        log:write("H;", emu.framecount(), ";", hp, "\n")
        log:flush()
        written = true
      end
    end
  end
end)

-- HADRON_SCRIPT : le script qui joue le film (screens.lua par défaut ; coverage.lua pour la carte
-- de couverture).
dofile("C:/hadron/tools/bizhawk-lua/" .. (os.getenv("HADRON_SCRIPT") or "screens.lua"))
