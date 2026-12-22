-- Phase 9, sous-étape 6 (audio), EXP-057, palier 2, pas 2d2 : les guets du son, partagés par les
-- films qui veulent noter les sons demandés (launch_film.lua, end_film.lua). ROM USA.
--
-- Image : le micro posé sur le pupitre du chef d'orchestre. Chaque fois que le jeu demande un
-- son (un bruitage d'un Robo, de l'arène, des écrans, une musique) ou en arrête un, on le note,
-- avec l'endroit du code qui l'a demandé. Lecture seule : guets d'exécution seulement.
-- Les mêmes guets que sound_probe.lua (pas 2b), plus la musique et les sons communs ; détail
-- des appels : docs/re/systems/sound.md.
--
-- Emploi, depuis un film :
--   dofile("C:/hadron/tools/bizhawk-lua/sound_hooks.lua")
--   sound_hooks(write, robo_table)
-- write(champs) : écrit une ligne (le film y ajoute ce qu'il veut : scène, image…) ;
-- robo_table(n) : l'adresse du pupitre du Robo n (1 = nous, 2 = l'adversaire), ou nil.
--
-- Lignes (champs après ce que le film ajoute ; « appel » = adresse de l'instruction d'appel) :
--   sR;robo;case;appel                 RoboSePlay (0x02035894) ; robo 1, 2, sinon le pupitre en hex
--   sA;table;case;appel                StageSePlay (0x02035650) ; table de l'arène en hex
--   sX;quoi;qui;case;fondu;appel       RoboSeStop, RoboSeStopArc, StageSeStop
--   sP;poignée;lecteur;dernier départ;compteur;appel
--                                      SoundHandleExPlay (0x02036E74) ; poignée « 1:n », « 2:n »
--                                      (pupitres), « a:n » (arène), « c:n » (table commune), sinon hex
--   sS;poignée;r1;r2;r3;[sp];[sp + 4]  NNS_SndArcPlayerStartSeqArcEx (0x020AEAE0) : un départ
--   sQ;r1;r2;r3;[sp];appel             NNS_SndArcPlayerStartSeqEx (0x020AEC14) : lecteur, banque,
--                                      priorité, séquence (départ d'une musique)
--   sM;nom;appel                       PlaySoundA (0x02037104) : musique demandée par son nom
--   sB;séquence;appel                  SoundBgmPlay (0x02037154)
--   sN;fondu;appel                     SoundBgmStop (0x02037408)
--   sC;n;appel                         SoundCommonSePlay (0x0203609C) : son commun n
--   sY;n;fondu;appel                   CommonSeStop (0x02035FEC)
--   sU;mode;archive;rang;appel         SoundCuePlay (0x02035EA0)

local SOUND_BUS = "ARM9 System Bus"
local HANDLE, ROBO_HANDLES, STAGE_HANDLES, COMMON_HANDLES = 0x18, 31, 8, 71
local COMMON_TABLE_AT = 0x020C7F6C

function sound_hooks(write, robo_table)
  local function reg(n) return emu.getregister("ARM9 r" .. n) end
  local function u32(addr) return memory.read_u32_le(addr, SOUND_BUS) end
  local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
  local function signed(v)
    v = v & 0xFFFFFFFF
    if v >= 0x80000000 then return v - 0x100000000 end
    return v
  end
  local function call() return hex((reg(14) & 0xFFFFFFFE) - 4) end
  local function text(addr)
    local chars = {}
    for i = 0, 31 do
      local c = memory.read_u8(addr + i, SOUND_BUS)
      if c == 0 then break end
      chars[#chars + 1] = string.char(c)
    end
    return table.concat(chars)
  end
  -- La table de l'arène, apprise au premier StageSePlay / StageSeStop.
  local stage_table = nil

  local function robo(t)
    for n = 1, 2 do
      if robo_table(n) == t then return tostring(n) end
    end
    return hex(t)
  end
  -- Une poignée décrite par sa table et son rang.
  local function handle(h)
    local tables = { { "1", robo_table(1), ROBO_HANDLES }, { "2", robo_table(2), ROBO_HANDLES },
      { "a", stage_table, STAGE_HANDLES }, { "c", u32(COMMON_TABLE_AT), COMMON_HANDLES } }
    for _, t in ipairs(tables) do
      local base = t[2]
      if base and base ~= 0 then
        local d = h - base
        if d >= 0 and d < t[3] * HANDLE and d % HANDLE == 0 then return t[1] .. ":" .. d // HANDLE end
      end
    end
    return hex(h)
  end

  event.on_bus_exec(function()
    write({ "sR", robo(reg(0)), reg(1), call() })
  end, 0x02035894, "SndRoboPlay")

  event.on_bus_exec(function()
    stage_table = reg(0)
    write({ "sA", hex(reg(0)), reg(1), call() })
  end, 0x02035650, "SndStagePlay")

  for name, addr in pairs({ RoboSeStop = 0x0203585C, RoboSeStopArc = 0x02035824,
    StageSeStop = 0x02035618 }) do
    event.on_bus_exec(function()
      local who
      if name == "StageSeStop" then
        stage_table = reg(0)
        who = hex(reg(0))
      else
        who = robo(reg(0))
      end
      write({ "sX", name, who, reg(1), signed(reg(2)), call() })
    end, addr, "Snd" .. name)
  end

  event.on_bus_exec(function()
    local h = reg(0)
    write({ "sP", handle(h), signed(reg(1)), u32(h + 4), u32(0x027FFC3C), call() })
  end, 0x02036E74, "SndHandlePlay")

  event.on_bus_exec(function()
    local sp = reg(13)
    write({ "sS", handle(reg(0)), signed(reg(1)), signed(reg(2)), signed(reg(3)),
      signed(u32(sp)), signed(u32(sp + 4)) })
  end, 0x020AEAE0, "SndStartSeqArc")

  event.on_bus_exec(function()
    write({ "sQ", signed(reg(1)), signed(reg(2)), signed(reg(3)), signed(u32(reg(13))), call() })
  end, 0x020AEC14, "SndStartSeq")

  event.on_bus_exec(function()
    write({ "sM", text(reg(0)), call() })
  end, 0x02037104, "SndPlaySoundA")

  event.on_bus_exec(function()
    write({ "sB", signed(reg(0)), call() })
  end, 0x02037154, "SndBgmPlay")

  event.on_bus_exec(function()
    write({ "sN", signed(reg(0)), call() })
  end, 0x02037408, "SndBgmStop")

  event.on_bus_exec(function()
    write({ "sC", signed(reg(1)), call() })
  end, 0x0203609C, "SndCommonPlay")

  event.on_bus_exec(function()
    write({ "sY", signed(reg(0)), signed(reg(1)), call() })
  end, 0x02035FEC, "SndCommonStop")

  event.on_bus_exec(function()
    write({ "sU", signed(reg(0)), signed(reg(1)), signed(reg(2)), call() })
  end, 0x02035EA0, "SndCuePlay")
end
