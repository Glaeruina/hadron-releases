-- 12.4 (EXP-073, d5) : les matrices des nœuds du Robo des menus (page Enemy, scène de fin),
-- pour juger les jambes leg001 en modèle hi. ROM USA. Lancé par l'assistant, configuration à part.
--
-- Image : quand le jeu dessine les jambes du Robo des menus, il appelle un rappel
-- (EndLegsJointLoadMtx, 0x020F8FB8, overlay 0) qui charge la matrice de dessin d'un nœud du
-- corps. À ce moment, on recopie les 20 fiches de nœuds du Robo (0x1F0 octets chacune,
-- de l'objet + 0x6C ; l'objet est pointé par 0x0211800C ; matrice de dessin en + 0xB8).
--
-- Sortie : <HADRON_OUT>menu_robo_nodes.log
--   #;départ;image de l'émulateur
--   N;image;objet;n° de l'os des jambes (r0 → +1);nœud k;124 mots de la fiche (hexa)
-- une fois par image et par Robo (le premier appel de l'image), aux images de HADRON_NODES_AT
-- (images du film, séparées par des virgules : « a-b » pour une plage).
-- Puis le script HADRON_NEXT (npc_one_hp.lua par défaut, qui lit HADRON_SCRIPT).

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local base = tonumber(os.getenv("HADRON_BASE") or "") or emu.framecount()
local log = assert(io.open(DIR .. "menu_robo_nodes.log", "w"))
log:write("#;départ;", base, "\n")

local wanted = {}
for part in (os.getenv("HADRON_NODES_AT") or ""):gmatch("[^,]+") do
  local a, b = part:match("^(%d+)%-(%d+)$")
  if a then
    for n = tonumber(a), tonumber(b) do wanted[n] = true end
  else
    wanted[tonumber(part)] = true
  end
end

-- HADRON_NODES_HOOK : une autre adresse guettée (EndLegsJointCallback, 0x020F8D70, celui du
-- Robo de fin), son premier mot dans HADRON_NODES_WORD (hexa).
local HOOK = tonumber(os.getenv("HADRON_NODES_HOOK") or "", 16) or 0x020F8FB8
local FIRST_WORD = tonumber(os.getenv("HADRON_NODES_WORD") or "", 16) or 0xE92D4000 -- l'overlay 0
local ROBO = 0x0211800C
local done = {}

local seen = 0
event.on_bus_exec(function()
  local now = emu.framecount() - base
  if os.getenv("HADRON_NODES_DEBUG") and (seen < 5 or (now > 1150 and now ~= seen)) then
    seen = now > 1150 and now or seen + 1
    log:write("D;", emu.framecount() - base, ";", string.format("%08X", memory.read_u32_le(HOOK, BUS)), "\n")
    log:flush()
  end
  if memory.read_u32_le(HOOK, BUS) ~= FIRST_WORD then return end
  local image = emu.framecount() - base
  if not wanted[image] then return end
  local robo = memory.read_u32_le(ROBO, BUS)
  local key = image .. ":" .. robo
  if done[key] then return end
  done[key] = true
  local bone = memory.read_u8(memory.read_u32_le(emu.getregister("ARM9 r0"), BUS) + 1, BUS)
  for k = 0, 19 do
    local node = robo + 0x6C + 0x1F0 * k
    local t = {}
    for i = 0, 123 do t[#t + 1] = string.format("%08X", memory.read_u32_le(node + 4 * i, BUS)) end
    log:write("N;", image, ";", string.format("%08X", robo), ";", bone, ";", k, ";",
      table.concat(t, ";"), "\n")
  end
  log:flush()
end, HOOK, "MenuRoboNodes")

dofile("C:/hadron/tools/bizhawk-lua/" .. (os.getenv("HADRON_NEXT") or "npc_one_hp.lua"))
