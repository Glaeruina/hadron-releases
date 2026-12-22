-- Phase 11, étape 11.1 (EXP-065, partie e2a) : le Robo en 3D de la fiche du bas de la carte.
-- ROM USA. Lancé par l'assistant.
--
-- Image : le Robo de la fiche ne bouge pas pendant la promenade. On laisse donc la carte
-- tourner sans toucher à rien, et à deux moments (images 20 et 200 depuis la sauvegarde) on
-- arrête l'émulateur pour qu'un seul appel Python (gpu3d_read.py full) recopie ce que la puce
-- 3D va dessiner : polygones et sommets, lampes, registres, mémoire des textures. On
-- photographie l'écran qui en sort (image suivante). On recopie aussi la fiche de la scène du
-- Robo montré (RoboViewScene, pointeur D + 0x154A8 du directeur D = [0x02167190]) et le bloc
-- de la sauvegarde (fiche d'équipement n° 0 en 0x020CC010).
--
-- Sortie (dossier traces/map/robo/ à créer avant ; Python crée vram/) :
--   map_robo.log      #;départ;image ; #;relevé;N;N+1 puis les lignes de Python (F, L, Y, W,
--                     R, V) ; B (registres lus par le bus) ; S;image;fichier (capture) ;
--                     P;image;adresse de la scène
--   scene_<N>.bin     la scène du Robo montré, 0x3C14 octets (0x3844 + la fiche 0x3D0)
--   save_game.bin     0x020CB4E8, 0x56B8 octets (SaveGameBlockGet)
--   map_robo.err      sortie et erreurs de Python (vide si tout va bien)
-- Lancement (par l'assistant, après python -I tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--load-state=C:/Emulators/BizHawk/NDS/State/explo-map.State"
--   "--lua=C:/hadron/tools/bizhawk-lua/map_robo.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local DIR = "C:/hadron/traces/map/robo/"
local LOG = DIR .. "map_robo.log"
local ERR = DIR .. "map_robo.err"
local VRAM = DIR .. "vram"
local AT = { 20, 200 }
local LAST = 210

dofile("C:/hadron/tools/bizhawk-lua/gpu3d.lua")

-- Le journal est rouvert à chaque écriture : Python y ajoute ses lignes entre deux.
local function write(...)
  local f = assert(io.open(LOG, "a"))
  f:write(table.concat({ ... }, ";"), "\n")
  f:close()
end
do
  local f = assert(io.open(LOG, "w"))
  f:close()
end

local function dump(path, addr, len)
  local f = assert(io.open(DIR .. path, "wb"))
  local bytes = {}
  for k = 0, len - 1 do bytes[#bytes + 1] = string.char(memory.read_u8(addr + k, BUS)) end
  f:write(table.concat(bytes))
  f:close()
end

local base = emu.framecount()
write("#", "départ", base)
dump("save_game.bin", 0x020CB4E8, 0x56B8)

local probe_at, shot_at = {}, {}
for _, i in ipairs(AT) do
  probe_at[base + i] = true
  shot_at[base + i + 1] = true
end

local function bus_registers(n)
  local cnt = {}
  for a = 0x04000240, 0x04000249 do
    if a ~= 0x04000247 then cnt[#cnt + 1] = string.format("%02X", memory.read_u8(a, BUS)) end
  end
  write("B", n, table.concat(cnt, ","),
    string.format("%08X", memory.read_u32_le(0x04000060, BUS)),
    string.format("%08X", memory.read_u32_le(0x04000000, BUS)),
    string.format("%04X", memory.read_u16_le(0x04000008, BUS)),
    string.format("%04X", memory.read_u16_le(0x04000050, BUS)),
    string.format("%04X", memory.read_u16_le(0x04000052, BUS)),
    string.format("%04X", memory.read_u16_le(0x0400006C, BUS)))
end

event.onframeend(function()
  local n = emu.framecount()
  if probe_at[n] then
    probe_at[n] = nil
    local d = memory.read_u32_le(0x02167190, BUS)
    local scene = memory.read_u32_le(d + 0x154A8, BUS)
    write("P", n, string.format("%08X", scene))
    if scene >= 0x02000000 and scene < 0x02400000 then
      dump("scene_" .. (n - base) .. ".bin", scene, 0x3C14)
    end
    write("#", "relevé", n, n + 1)
    bus_registers(n)
    if not gpu3d_read("full", LOG, n, ERR, VRAM) then write("#", "erreur Python", n) end
  end
  if shot_at[n] then
    shot_at[n] = nil
    local file = DIR .. "robo_" .. (n - base) .. ".png"
    client.screenshot(file)
    write("S", n, file)
  end
  if n >= base + LAST then
    client.exit()
  end
end)
