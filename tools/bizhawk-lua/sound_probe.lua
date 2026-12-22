-- Phase 9, sous-étape 6 (audio), EXP-057, palier 2, pas 2b : les bruitages demandés par le
-- jeu, pas à pas, dans les films de pickup_film.lua (que Hadron rejoue). ROM USA.
--
-- Image : on écoute le chef d'orchestre. À chaque fois que le jeu dit « joue la case n du
-- pupitre de tel Robo » (RoboSePlay), « joue le bruitage n de l'arène » (StageSePlay) ou
-- « arrête », on le note avec l'image et l'endroit du code qui l'a dit ; et on note ce qui
-- part vraiment vers le pilote (NNS_SndArcPlayerStartSeqArcEx, le seul point de départ des
-- bruitages, docs/re/systems/sound.md). Lecture seule : guets d'exécution seulement.
--
-- Sortie (dossier traces/probe/sound/, à créer avant) :
--   <scène>.log         le film (format de pickup_film.lua ; doit être identique à
--                       traces/pickup_<scène>.log : même scène, mêmes touches)
--   <scène>_sound.log   les demandes, champs séparés par « ; », image = emu.framecount() :
--     #;son;<scène>;image                      en tête
--     R;image;robo;case;appel                  entrée de RoboSePlay (0x02035894) : robo 1 =
--                                              notre Robo, 2 = l'adversaire (table r0 comparée
--                                              à [S + 0x304 + 0x734]), sinon la table en hex ; case r1 ;
--                                              appel = adresse de l'instruction d'appel (retour − 4)
--     A;image;table;n;appel                    entrée de StageSePlay (0x02035650), table de l'arène
--     X;image;quoi;table;n;durée;appel         arrêts : RoboSeStop (0x0203585C), RoboSeStopArc
--                                              (0x02035824), StageSeStop (0x02035618)
--     P;image;poignée;lecteur;dernier départ;compteur;appel
--                                              entrée de SoundHandleExPlay (0x02036E74) : poignée
--                                              décrite (1:n, 2:n = case n d'un Robo, sinon hex),
--                                              lecteur r1, [poignée + 4] (image du dernier départ)
--                                              et le compteur d'images [0x027FFC3C] (règle « une
--                                              fois par image »)
--     S;image;poignée;r1;r2;r3;[sp];[sp + 4]   entrée de NNS_SndArcPlayerStartSeqArcEx
--                                              (0x020AEAE0) : ce qui part vraiment (arguments
--                                              bruts, sens à lire : lecteur, banque, priorité,
--                                              archive, rang [HYPOTHÈSE d'après le SDK])
--     B;image;séquence;appel                   entrée de SoundBgmPlay (0x02037154) : la musique
--
-- Lancement (par l'assistant, après check.py), en plusieurs instances :
--   mkdir -p C:/hadron/traces/probe/sound
--   python -I tools/bizhawk-lua/parallel.py tools/bizhawk-lua/sound_probe.lua 5 --var PICKUP_ONLY <scènes…>
-- Pas par le serveur (server.lua) : PICKUP_SCENES et PICKUP_DONE y resteraient posées.

local BUS = "ARM9 System Bus"
local DIR = "C:/hadron/traces/probe/sound/"
local REL = "probe/sound/"
local OURS_S, FOE_S = 0x021C0248, 0x021C3D14 -- les deux Robos du garage (S, S₂)
-- Le pupitre de 31 poignées : RoboBody.sound_table (+ 0x734), le corps étant en S + 0x304
-- (le jeu le lit par [[bombe + 0x48] + 0x734], Bomb.owner = RoboBody*).
local TABLE_AT = 0x304 + 0x734
local HANDLE, HANDLES = 0x18, 31

local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function signed(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function u32(addr) return memory.read_u32_le(addr, BUS) end
local function call() return hex((reg(14) & 0xFFFFFFFE) - 4) end

-- Quel Robo possède ce pupitre (table de 31 poignées) ?
local function robo(table_ptr)
  if table_ptr == u32(OURS_S + TABLE_AT) then return "1" end
  if table_ptr == u32(FOE_S + TABLE_AT) then return "2" end
  return hex(table_ptr)
end

-- Une poignée décrite : « 1:n » ou « 2:n » si c'est la case n d'un pupitre de Robo.
local function handle(h)
  for who, s in pairs({ ["1"] = OURS_S, ["2"] = FOE_S }) do
    local d = h - u32(s + TABLE_AT)
    if d >= 0 and d < HANDLES * HANDLE and d % HANDLE == 0 then return who .. ":" .. d // HANDLE end
  end
  return hex(h)
end

local file, file_scene = nil, nil
local function journal()
  local scene = FILM_SCENE
  if scene ~= file_scene then
    if file then file:close() end
    file, file_scene = nil, scene
    if scene then
      file = assert(io.open(DIR .. scene .. "_sound.log", "w"))
      file:write("#;son;", scene, ";", emu.framecount(), "\n")
    end
  end
  return file
end
local function write(fields) file:write(table.concat(fields, ";"), "\n") end

event.on_bus_exec(function()
  if not journal() then return end
  write({ "R", emu.framecount(), robo(reg(0)), reg(1), call() })
end, 0x02035894, "SndRoboPlay")

event.on_bus_exec(function()
  if not journal() then return end
  write({ "A", emu.framecount(), hex(reg(0)), reg(1), call() })
end, 0x02035650, "SndStagePlay")

for name, addr in pairs({ RoboSeStop = 0x0203585C, RoboSeStopArc = 0x02035824,
  StageSeStop = 0x02035618 }) do
  event.on_bus_exec(function()
    if not journal() then return end
    local who = name == "StageSeStop" and hex(reg(0)) or robo(reg(0))
    write({ "X", emu.framecount(), name, who, reg(1), signed(reg(2)), call() })
  end, addr, "Snd" .. name)
end

event.on_bus_exec(function()
  if not journal() then return end
  local h = reg(0)
  write({ "P", emu.framecount(), handle(h), signed(reg(1)), u32(h + 4), u32(0x027FFC3C), call() })
end, 0x02036E74, "SndHandlePlay")

event.on_bus_exec(function()
  if not journal() then return end
  local sp = reg(13)
  write({ "S", emu.framecount(), handle(reg(0)), signed(reg(1)), signed(reg(2)), signed(reg(3)),
    signed(u32(sp)), signed(u32(sp + 4)) })
end, 0x020AEAE0, "SndStartSeqArc")

event.on_bus_exec(function()
  if not journal() then return end
  write({ "B", emu.framecount(), signed(reg(0)), call() })
end, 0x02037154, "SndBgmPlay")

event.onframeend(function()
  if file then file:flush() end
  if FILM_SCENE == nil and file then journal() end
end)
PICKUP_DONE = function()
  if file then file:close() end
  file, file_scene = nil, nil
end

-- Toutes les scènes de pickup_film.lua, telles quelles, mais filmées dans traces/probe/sound/.
PICKUP_SCENES = function(t)
  local scenes = {}
  for _, s in ipairs(t.scenes) do
    local copy = {}
    for k, v in pairs(s) do copy[k] = v end
    copy.out = REL .. s.name .. ".log"
    scenes[#scenes + 1] = copy
  end
  -- Bilan de la Phase 9, point 3 : la scène « surcharge » d'effects_probe.lua, recopiée (son
  -- film doit être identique à traces/probe/effects/surcharge.log, que Hadron rejoue) : les
  -- balles éteintes (case 23 par GunQuenchBullets, jamais relevée).
  local play, at, B = t.play, t.at, t.B
  scenes[#scenes + 1] = {
    name = "surcharge",
    out = REL .. "surcharge.log",
    gun = "gun023",
    ours = at(-70, 15),
    foe = at(-30, 15),
    script = function()
      play("repos", {}, 10)
      play("B et B adverse 1", B, 2, t.FOE_B)
      for k = 1, 3 do
        for j = 1, 11 do
          play("après B " .. k .. "." .. j, {}, 4)
          play("B " .. k .. "." .. j, B, 2)
        end
        play("B et B adverse " .. (k + 1), B, 2, t.FOE_B)
      end
      play("après", {}, 300)
    end,
  }
  return scenes
end

dofile("C:/hadron/tools/bizhawk-lua/pickup_film.lua")
