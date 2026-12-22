-- Phase 9, sous-étapes 3 + 4, palier C (EXP-042, relevé 1) : les grands textes du combat,
-- « READY », « 3, 2, 1 », « LAUNCH! » et « KO », image par image. ROM USA. Lancé par l'assistant.
-- Aucun appel externe : tout est lu par le bus de l'ARM9.
--
-- Image : on filme le haut de l'écran pendant que ces textes passent. Le jeu les dessine comme
-- « START Back » (HudDrawAnims, 0x021003F0) : des objets animés du HUD (`[H + 0x5F0]`, 0x54
-- octets chacun, `+8` = allumé), et un objet à part pour le KO (`[H + 0x5FC]`). On note l'état
-- de ces objets avant chaque dessin, l'OAM du haut, les registres et une capture.
--
-- Deux parties (une par lancement de BizHawk), choisies par BANNER_PART :
--   "launch" (défaut) : launch_film.lua, scènes rien et a_intro (A pendant l'intro : le jeu
--                       appelle HudStartAnim avec n = 2 au lieu de 0, code lu), arène stage001 ;
--                       son journal : traces/launch_film_stage001_banner.log ;
--   "ko"              : end_film.lua (banner_ko.lua), scènes parfaite et defaite, 8 s après le
--                       KO ; son journal : traces/banner/banner_ko_film.log.
--
-- Sortie : traces/banner/banner_<partie>.log
--   #;scène;nom;image                    chargement d'une scène
--   N;image;n                            appel de HudStartAnim (0x020FEDCC), r1 = n
--   A;image;H;nombre;i;mots…             entrée de HudDrawAnims : chaque objet i allumé
--                                        (1 ≤ i < nombre = u16 [[H + 0x5E0]]), 0x54 octets en
--                                        hex ; i = K pour l'objet du KO [H + 0x5FC]
--   O;image;octets                       fin d'image : l'OAM du haut entière (0x07000000,
--                                        1 024 octets, hex), quand elle change
--   G;image;DISPCNT A;BLDCNT A;BLDALPHA A;MASTER_BRIGHT A;MASTER_BRIGHT B
--                                        fin d'image, quand ils changent (hex)
--   V;image;octets                       la VRAM des OBJ du haut (0x06400000, 64 Kio), deux fois
--                                        par scène : à la fin de l'image du premier N, et 10
--                                        images plus tard (relevé 2 : la copie des tuiles du KO
--                                        est faite entre les deux)
--   Q;image;octets                       la palette des OBJ du haut (0x05000200, 512 octets),
--                                        avec V
--   S;image;fichier                      capture des deux écrans (256 × 384)
-- Fenêtre notée : de chaque N jusqu'à 8 images après que plus rien n'est allumé ; partie ko :
-- en plus, toutes les images du KO (phase 6) jusqu'à 40 images après le verdict.
-- Le dossier traces/banner/ doit exister.
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/banner_probe.lua" "C:/hadron/rom/cra-usa.nds"
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/banner_ko.lua" "C:/hadron/rom/cra-usa.nds"

local PART = BANNER_PART or "launch"
local BUS = "ARM9 System Bus"
local DIR = "C:/hadron/traces/banner/"
local COMBAT = 0x021C9A3C
local SHOTS_PER_SCENE = 900
local TAIL = 8

local out = assert(io.open(DIR .. "banner_" .. PART .. ".log", "w"))
local function hex_bytes(addr, len)
  local bytes = memory.read_bytes_as_array(addr, len, BUS)
  local t = {}
  for i = 1, #bytes do t[i] = string.format("%02X", bytes[i]) end
  return table.concat(t)
end
local function hex16(addr) return string.format("%04X", memory.read_u16_le(addr, BUS)) end
local function hex32(addr) return string.format("%08X", memory.read_u32_le(addr, BUS)) end
local function u32(addr) return memory.read_u32_le(addr, BUS) end

local scene_name = "?"
local scene_index = 0
local dumped = false      -- V et Q déjà écrits dans cette scène
local dump_due = false    -- à écrire à la fin de cette image
local redump_at = nil     -- une seconde copie, 10 images après le premier départ (la copie des
                          -- tuiles du KO, mise en file, n'est pas faite à la fin de l'image du
                          -- départ : relevé 1)
local lit_until = -1      -- dernière image de la fenêtre notée
local shots = 0
local ko_at, verdict_at = nil, nil
local last_oam, last_regs = nil, nil

local function scenes()
  if PART == "ko" then return { "parfaite", "defaite" } end
  return { "rien", "a_intro" }
end

-- HudStartAnim (H, n) : un texte démarre.
event.on_bus_exec(function()
  local n = emu.framecount()
  out:write("N;", n, ";", emu.getregister("ARM9 r1"), "\n")
  if not dumped then
    dump_due = true
    redump_at = n + 10
  end
  if lit_until < n + TAIL then lit_until = n + TAIL end
end, 0x020FEDCC, "BannerStart")

-- HudDrawAnims (H, OAM, …) : l'état des objets avant leur dessin (avant AnimCellAdvance).
event.on_bus_exec(function()
  local h = emu.getregister("ARM9 r0")
  local objects = u32(h + 0x5F0)
  local count = memory.read_u16_le(u32(h + 0x5E0), BUS)
  local n = emu.framecount()
  local any = false
  for i = 1, count - 1 do
    local at = objects + 0x54 * i
    if u32(at + 8) ~= 0 then
      out:write("A;", n, ";", string.format("%08X", h), ";", count, ";", i, ";",
        hex_bytes(at, 0x54), "\n")
      any = true
    end
  end
  local ko = u32(h + 0x5FC)
  if ko ~= 0 and u32(ko + 8) ~= 0 then
    out:write("A;", n, ";", string.format("%08X", h), ";", count, ";K;", hex_bytes(ko, 0x54), "\n")
    any = true
  end
  if any and lit_until < n + TAIL then lit_until = n + TAIL end
end, 0x021003F0, "BannerDraw")

-- Partie ko : le KO et le verdict, d'après la phase du combat et le verdict rangé.
if PART == "ko" then
  event.on_bus_exec(function()
    if verdict_at == nil then verdict_at = emu.framecount() end
  end, 0x020E8410, "BannerVerdict")
end

event.onframeend(function()
  local n = emu.framecount()
  if PART == "ko" then
    if ko_at == nil and memory.read_s32_le(COMBAT + 0x34, BUS) == 6 then ko_at = n end
    if ko_at ~= nil and (verdict_at == nil or n <= verdict_at + 40) then
      if lit_until < n then lit_until = n end
    end
  end
  if n == redump_at then dump_due = true end
  if dump_due then
    out:write("V;", n, ";", hex_bytes(0x06400000, 0x10000), "\n")
    out:write("Q;", n, ";", hex_bytes(0x05000200, 0x200), "\n")
    dump_due, dumped = false, true
  end
  if n > lit_until then return end
  local oam = hex_bytes(0x07000000, 0x400)
  if oam ~= last_oam then
    out:write("O;", n, ";", oam, "\n")
    last_oam = oam
  end
  -- (BLDY, 0x04000054, est en écriture seule : melonDS refuse de le lire.)
  local regs = table.concat({ hex32(0x04000000), hex16(0x04000050), hex16(0x04000052),
    hex16(0x0400006C), hex16(0x0400106C) }, ";")
  if regs ~= last_regs then
    out:write("G;", n, ";", regs, "\n")
    last_regs = regs
  end
  if shots < SHOTS_PER_SCENE then
    local file = DIR .. PART .. "_" .. scene_name .. "_" .. n .. ".png"
    client.screenshot(file)
    out:write("S;", n, ";", file, "\n")
    shots = shots + 1
  end
end, "BannerFrame")

-- Chaque scène commence par un savestate.load : on remet les compteurs à zéro.
local load = savestate.load
pcall(function()
  savestate.load = function(...)
    scene_index = scene_index + 1
    scene_name = scenes()[scene_index] or "?"
    dumped, dump_due, lit_until, shots, redump_at = false, false, -1, 0, nil
    ko_at, verdict_at, last_oam, last_regs = nil, nil, nil, nil
    local r = load(...)
    out:write("#;scène;", scene_name, ";", emu.framecount(), "\n")
    return r
  end
end)
local exit = client.exit
pcall(function()
  client.exit = function()
    out:close()
    exit()
  end
end)

if PART == "ko" then
  END_SCENES = {
    { name = "parfaite", foe_hp = 1, our_hp = nil, mute = true },
    { name = "defaite", foe_hp = nil, our_hp = 1, mute = false },
  }
  END_QUIET = 8
  END_SECONDS = 8
  END_SHOTS = false
  END_LOG = "../banner/banner_ko_film.log"
  dofile("C:/hadron/tools/bizhawk-lua/end_film.lua")
else
  LAUNCH_FILM_ARENAS = { "stage001" }
  LAUNCH_FILM_SCENES = { "rien", "a_intro" }
  LAUNCH_FILM_SUFFIX = "_banner"
  dofile("C:/hadron/tools/bizhawk-lua/launch_film.lua")
end
