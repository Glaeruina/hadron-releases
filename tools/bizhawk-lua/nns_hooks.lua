-- Phase 9, sous-étape 6 (audio), EXP-057, palier 3, pas 3f2 : les guets sur la couche son de
-- l'ARM9 (NitroSystem), partagés par les films qui veulent relier les demandes de sons au
-- pilote de l'ARM7. ROM USA.
--
-- Image : la caméra posée cette fois sur le bureau du chef d'orchestre. À chaque tour de son
-- travail (NNS_SndMain), on photographie ses 16 lecteurs, ses listes et ses groupes, puis on
-- note chaque commande qu'il écrit pour le pilote, et l'instant (en cycles) où il les envoie.
-- Lecture seule : guets d'exécution seulement. Règles lues : docs/re/systems/sound.md, « De
-- l'ARM9 au pilote ».
--
-- Emploi, depuis un film :
--   dofile("C:/hadron/tools/bizhawk-lua/nns_hooks.lua")
--   nns_hooks(write)
--
-- Lignes (champs après ce que le film ajoute ; c = emu.totalexecutedcycles(), décimal) :
--   nM;c                         entrée de NNS_SndMain (0x020ABEB8)
--   nD;quoi;n;octets             ce qui a changé, lu à l'entrée de NNS_SndMain : P lecteur n de
--                                NitroSystem (SndSeqPlayers, 0x44 octets), L listes (n = 0 :
--                                les libres 0x020E1224, 1 : les actifs 0x020E1230 ; 12 octets),
--                                G groupe n (0, 10, 11 ; SndPlayerSlot, 0x24 octets),
--                                B musique (SoundBgmCurrent, SoundBgmGroupVolume, SoundBgmFadeUp,
--                                SoundBgmFadeStep : 4 mots)
--   nF;c;appel                   SND_FlushCommand (0x02098824) : l'envoi des commandes à l'ARM7
--   nC;c;quoi;arguments          une commande pour le pilote : S préparer (lecteur, données,
--                                décalage, banque), G lancer (lecteur), X arrêter (lecteur),
--                                V atténuation (lecteur, valeur), P priorité (lecteur, valeur)
--   nV;c;groupe;volume;appel     NNS_SndPlayerSetPlayerVolume (volume d'un groupe)
--   nA;c;quoi;appel;arguments    un appel à NitroSystem (pas 3f3a) : S départ d'un bruitage
--                                (NNS_SndArcPlayerStartSeqArcEx : poignée, groupe, banque,
--                                priorité, archive, rang), Q départ d'une séquence
--                                (NNS_SndArcPlayerStartSeqEx : poignée, groupe, banque, priorité,
--                                séquence), X arrêt d'une poignée (NNS_SndPlayerStopSeq : poignée,
--                                images de fondu), Y arrêt par archive et rang, Z arrêt d'un
--                                groupe (groupe, images), A arrêt de tout (images), K arrêt de
--                                tout le son (NNS_SndStopSoundAll), R poignée libérée
--                                (NNS_SndHandleReleaseSeq : poignée) ; « appel » = l'instruction
--                                qui appelle (les appels internes de NitroSystem en sont aussi)
-- Nombres en hexadécimal, sauf c et n.

local NNS_BUS = "ARM9 System Bus"
local NNS_HEX = {}
for b = 0, 255 do NNS_HEX[b] = string.format("%02X", b) end

function nns_hooks(write)
  local function reg(n) return emu.getregister("ARM9 r" .. n) end
  local function hex(v) return string.format("%X", v & 0xFFFFFFFF) end
  local function cycles()
    local ok, value = pcall(emu.totalexecutedcycles)
    return ok and tostring(value) or "-"
  end
  local function bytes(addr, size)
    local raw = memory.read_bytes_as_array(addr, size, NNS_BUS)
    local parts = {}
    for i = 1, size do parts[i] = NNS_HEX[raw[i]] end
    return table.concat(parts)
  end
  local function call() return hex((reg(14) & 0xFFFFFFFE) - 4) end
  local last = {}
  local function changed(kind, n, text)
    local key = kind .. n
    if last[key] ~= text then
      last[key] = text
      write({ "nD", kind, n, text })
    end
  end

  event.on_bus_exec(function()
    write({ "nM", cycles() })
    for n = 0, 15 do changed("P", n, bytes(0x020E123C + 0x44 * n, 0x44)) end
    changed("L", 0, bytes(0x020E1224, 12))
    changed("L", 1, bytes(0x020E1230, 12))
    for _, n in ipairs({ 0, 10, 11 }) do changed("G", n, bytes(0x020E167C + 0x24 * n, 0x24)) end
    local bgm = {}
    for _, at in ipairs({ 0x020BAA9C, 0x020BAA7C, 0x020BAA94, 0x020C7F44 }) do
      bgm[#bgm + 1] = hex(memory.read_u32_le(at, NNS_BUS))
    end
    changed("B", 0, table.concat(bgm, ","))
  end, 0x020ABEB8, "nns_main", NNS_BUS)

  event.on_bus_exec(function()
    write({ "nF", cycles(), call() })
  end, 0x02098824, "nns_flush", NNS_BUS)

  local commands = {
    { "S", 0x0209841C, 4 },
    { "G", 0x020983F0, 1 },
    { "X", 0x02098450, 1 },
    { "V", 0x020983D8, 2 },
    { "P", 0x020983C0, 2 },
  }
  for _, c in ipairs(commands) do
    local kind, addr, count = c[1], c[2], c[3]
    event.on_bus_exec(function()
      local fields = { "nC", cycles(), kind }
      for k = 0, count - 1 do fields[#fields + 1] = hex(reg(k)) end
      write(fields)
    end, addr, "nns_cmd_" .. kind, NNS_BUS)
  end

  event.on_bus_exec(function()
    write({ "nV", cycles(), hex(reg(0)), hex(reg(1)), call() })
  end, 0x020ACAAC, "nns_group_volume", NNS_BUS)

  -- Les appels à NitroSystem : (quoi, adresse, registres lus, mots lus sur la pile).
  local calls = {
    { "S", 0x020AEAE0, 4, 2 },
    { "Q", 0x020AEC14, 4, 1 },
    { "X", 0x020AC9D0, 2, 0 },
    { "Y", 0x020AC900, 3, 0 },
    { "Z", 0x020AC96C, 2, 0 },
    { "A", 0x020AC8C0, 1, 0 },
    { "K", 0x020ABE64, 0, 0 },
    { "R", 0x020AC89C, 1, 0 },
  }
  for _, c in ipairs(calls) do
    local kind, addr, regs, words = c[1], c[2], c[3], c[4]
    event.on_bus_exec(function()
      local fields = { "nA", cycles(), kind, call() }
      for k = 0, regs - 1 do fields[#fields + 1] = hex(reg(k)) end
      for k = 0, words - 1 do fields[#fields + 1] = hex(memory.read_u32_le(reg(13) + 4 * k, NNS_BUS)) end
      write(fields)
    end, addr, "nns_call_" .. kind, NNS_BUS)
  end
end
