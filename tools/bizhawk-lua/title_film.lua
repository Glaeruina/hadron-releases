-- Phase 11, écran-titre, partie a (EXP-068) : le film de l'écran-titre (TitleScreenRun, ov003,
-- appelé par Main), depuis l'allumage : logos, film d'ouverture, écran « Touch to Start!! »,
-- menu principal, démos d'attente. ROM USA. Lancé par l'assistant avec une configuration de BizHawk
-- à part (--config, dossier des sauvegardes à soi) : la sauvegarde du développeur n'est jamais
-- touchée.
--
-- Image : comme battle_data_film.lua (une photo des deux écrans à chaque image, l'état 2D aux
-- images choisies), plus un carnet des tours de l'écran-titre et les écrans que Main lance
-- autour (logos, films, combats).
--
-- Sortie (dossier <HADRON_OUT> et ses sous-dossiers title_<N>/ à créer avant ; N = image de
-- l'émulateur, celle du départ + l'image du film ; depuis l'allumage, départ = 0) :
--   screens.log, <image>.png    le film (screens.lua)
--   probe2d.log, title_<N>/     l'état 2D aux images de HADRON_PROBE (probe2d.lua)
--   title.log                   #;départ;image de l'émulateur
--                               L;image                          CompanyLogosRun (0x0211AE8C)
--                               M;image;n° de film;sautable      MoviePlayerRun (0x02046BD8)
--                               U;image;demande (mot +0)         UpperLoopB (0x0201607C)
--                               V;image;fiche de sortie;mode (+0) TitleScreenRun (0x02119628)
--                               X;image;code rendu               TitleScreenResultCode, au retour
--                               E;image                          TitleScreenShutdown (0x021197C0)
--                               S;image;r0;r1        SoundCommonSePlay (0x0203609C)
--                               C;image;r0;r1;r2     SoundCuePlay (0x02035EA0)
--                               B;image;MASTER_BRIGHT des moteurs A et B, à chaque fin d'image
--                               W;image;VCOUNT       écriture de SWAP_BUFFERS (0x04000540)
--                               T, G, R              le carnet des tours (plus bas)
-- Lancement (sans --load-state : l'allumage) :
--   HADRON_OUT=C:/hadron/traces/menus/title/ HADRON_FRAMES=… HADRON_EVERY=1
--   HADRON_KEYS=C:/hadron/tools/bizhawk-lua/title.keys HADRON_PROBE=…
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--config=<copie de config.ini>"
--   "--lua=C:/hadron/tools/bizhawk-lua/title_film.lua"
--   "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")

local base = emu.framecount()
local at = {}
for n in (os.getenv("HADRON_PROBE") or ""):gmatch("%d+") do at[#at + 1] = base + tonumber(n) end

local log = assert(io.open(DIR .. "title.log", "w"))
log:write("#;départ;", base, "\n")

local function f() return emu.framecount() - base end
local function r(n) return emu.getregister("ARM9 r" .. n) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s8(a) return memory.read_s8(a, BUS) end
-- ov003 partage ses adresses avec ov000 : une entrée ne compte que si elle vient de main (lr).
local function from_main() local lr = r(14); return lr >= 0x02000000 and lr < 0x020C0000 end

local inside, title = false, nil
event.on_bus_exec(function()
  if from_main() then log:write("L;", f(), "\n") end
end, 0x0211AE8C, "TitleFilmLogos")
event.on_bus_exec(function()
  log:write("M;", f(), ";", r(2), ";", r(3), "\n")
end, 0x02046BD8, "TitleFilmMovie")
event.on_bus_exec(function()
  log:write("U;", f(), ";", s32(r(0)), "\n")
end, 0x0201607C, "TitleFilmUpper")
event.on_bus_exec(function()
  if not from_main() then return end
  inside = true
  log:write("V;", f(), ";", string.format("%08X", r(0)), ";", s32(r(0)), "\n")
end, 0x02119628, "TitleFilmRun")
event.on_bus_exec(function()
  if not inside then return end
  -- Retour de TitleScreenResultCode : le code est dans r0 quand lr est atteint.
  local back = r(14) & 0xFFFFFFFE
  local key
  key = event.on_bus_exec(function()
    log:write("X;", f(), ";", r(0), "\n")
    event.unregisterbyid(key)
  end, back, "TitleFilmCode")
end, 0x02118DA0, "TitleFilmResult")
event.on_bus_exec(function()
  if inside then log:write("E;", f(), "\n") end
  inside = false
end, 0x021197C0, "TitleFilmEnd")
event.on_bus_exec(function()
  if inside then log:write("S;", f(), ";", r(0), ";", r(1), "\n") end
end, 0x0203609C, "TitleFilmSound")
event.on_bus_exec(function()
  if inside then log:write("C;", f(), ";", r(0), ";", r(1), ";", r(2), "\n") end
end, 0x02035EA0, "TitleFilmCue")
event.onframeend(function()
  log:write("B;", f(), ";", memory.read_u16_le(0x0400006C, BUS), ";",
    memory.read_u16_le(0x0400106C, BUS), "\n")
end, "TitleFilmBright")
event.on_bus_write(function()
  if inside then log:write("W;", f(), ";", memory.read_u16_le(0x04000006, BUS), "\n") end
end, 0x04000540, "TitleFilmSwap")

-- Le carnet des tours, à l'entrée de TitleScreenStep (0x02119820 ; r0 = la scène, atlas
-- TitleScreen) :
--   T;image du film;choix (+4);sous-choix (+8);dernier (+0xC);état (+0x10);pas des fondus
--     (+0x14);partie (+0x18);sortie en fondu (+0x1C);attente (+0x20);dernier tic (+0x24, +0x28);
--     luminosités (+0x30, +0x31);entrées permises (+0x44);actions en cours (+0x48);
--     FramesSinceLastTick (0x020C85AC);
--     partie c : retour demandé (+0x2C);appel différé armé, attente (+0x34, +0x38);bloc
--     « appuie » P = +0x4368 : compteur (P), éclair (P + 0x14), appui (P + 0x1C);stylet
--     (TouchState 0x020C85CC) : relevé courant x, y, posé (+8, +0xA, +0xC), posé au relevé
--     d'avant (+4)
--   F;écran;en cours;sens;couleur;pas;niveau;attente   les deux fondus du bloc « appuie »
--     (P + 0x28 haut, P + 0x58 bas), comme battle_data_film.lua
--   G;16 mots de g_pad (0x020C85F4) : la manette lue par ce tour
--   K;image du film;0 remise à zéro, 1 comparaison;tics (64 bits, hexa)   les deux lectures
--     de ReadTickCounter dans TitleIdleTimeoutCheck (0x02119740, 0x02119768 : r0, r1)
--   R;image du film                    fin d'image (FrameEnd, ReadPad, 0x0204004C)
event.on_bus_exec(function()
  if not inside then return end
  local v = r(0)
  title = v
  local p = v + 0x4368
  local t = { "T", f(), s32(v + 4), s32(v + 8), s32(v + 0xC), s32(v + 0x10), s32(v + 0x14),
    u32(v + 0x18), u32(v + 0x1C), u32(v + 0x20), string.format("%08X%08X", u32(v + 0x28), u32(v + 0x24)),
    s8(v + 0x30), s8(v + 0x31), u32(v + 0x44), s32(v + 0x48), s32(0x020C85AC),
    u32(v + 0x2C), u32(v + 0x34), s32(v + 0x38), s32(p), u32(p + 0x14), u32(p + 0x1C),
    memory.read_u16_le(0x020C85D4, BUS), memory.read_u16_le(0x020C85D6, BUS),
    memory.read_u16_le(0x020C85D8, BUS), memory.read_u16_le(0x020C85D0, BUS) }
  log:write(table.concat(t, ";"), "\n")
  for _, at in ipairs({ 0x28, 0x58 }) do
    local fa = p + at
    log:write(table.concat({ "F", s32(fa), s32(fa + 4), s32(fa + 8), s32(fa + 0xC), s32(fa + 0x10),
      s32(fa + 0x14), s32(fa + 0x18) }, ";"), "\n")
  end
  local pad = { "G" }
  for k = 0, 15 do pad[#pad + 1] = string.format("%04X", memory.read_u16_le(0x020C85F4 + 2 * k, BUS)) end
  log:write(table.concat(pad, ";"), "\n")
end, 0x02119820, "TitleFilmTour")
event.on_bus_exec(function()
  if inside then log:write("R;", f(), "\n") end
end, 0x0204004C, "TitleFilmFrameEnd")
-- Partie e1 : les écrans que Main lance autour du titre, à l'entrée et au retour (lr) :
--   O;image;nom;r0 (entrée)      P;image;nom;r0 (retour : la valeur rendue)
-- GameFlowLoop (0x0202AFAC, l'aventure), PartsViewerMain (0x02146FC8, Battle Data),
-- OptionsMenuMain (0x02148EB0, System) ; ov003 partage ses adresses avec ov000 : seule une
-- entrée venue de main compte.
for _, s in ipairs({ { 0x0202AFAC, "GameFlowLoop" }, { 0x02146FC8, "PartsViewerMain" },
  { 0x02148EB0, "OptionsMenuMain" },
  -- Partie f-a : les démos (UpperLoopB, le lecteur de touches enregistrées, le combat).
  { 0x0201607C, "UpperLoopB" }, { 0x0204BD68, "PadReplayBegin" }, { 0x0204BBA0, "PadReplayEnd" },
  { 0x020012E4, "BattleFlowLoop" } }) do
  event.on_bus_exec(function()
    if not from_main() then return end
    log:write("O;", f(), ";", s[2], ";", r(0), "\n")
    local back = r(14) & 0xFFFFFFFE
    local key
    key = event.on_bus_exec(function()
      log:write("P;", f(), ";", s[2], ";", r(0), "\n")
      event.unregisterbyid(key)
    end, back, "TitleFilmBack" .. s[2])
  end, s[1], "TitleFilmOpen" .. s[2])
end
for k, at in ipairs({ 0x02119740, 0x02119768 }) do
  event.on_bus_exec(function()
    if inside then
      log:write("K;", f(), ";", k - 1, ";", string.format("%08X%08X", r(1), r(0)), "\n")
    end
  end, at, "TitleFilmTick" .. k)
end

local exit = client.exit
client.exit = function()
  log:close()
  exit()
end

FILM_SCENE = "title"
PROBE2D_AT = { title = at }
PROBE2D_DIR = DIR
PROBE2D_LIBRARY = true
dofile("C:/hadron/tools/bizhawk-lua/probe2d.lua")
dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
