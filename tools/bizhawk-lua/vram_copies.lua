-- 12.4 (EXP-073, d5) : les copies vers la VRAM autour du chargement de la scène de fin (les
-- textures de saleté du Robo de fin, versées par tranches). ROM USA. Lancé par l'assistant,
-- configuration à part.
--
-- Image : le jeu range de grosses copies dans une file (QueueVramCopyLarge), puis, à chaque fin
-- de tour, en verse au plus 0x5000 octets dans la file des copies faites au VBlank
-- (VramCopyLargeQueueFlush → QueueVramCopy). On note chacune de ces étapes.
--
-- Sortie : <HADRON_OUT>vram_copies.log, de HADRON_COPY_FROM à HADRON_COPY_TO (images de
-- l'émulateur) :
--   L;image;VCOUNT;r0;r1;r2;r3   QueueVramCopyLarge (0x0203E7B0 : genre, destination, source, taille)
--   F;image;VCOUNT;total         entrée de VramCopyLargeQueueFlush (0x0203E6D0) ; total des
--                                transferts déjà en attente (0x020E11F0)
--   Q;image;VCOUNT;r0;r1;r2;r3   QueueVramCopy (0x0203E6B4)
-- Puis le script HADRON_NEXT (screens.lua par défaut).

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local FROM = tonumber(os.getenv("HADRON_COPY_FROM") or "0")
local TO = tonumber(os.getenv("HADRON_COPY_TO") or "0")
local log = assert(io.open(DIR .. "vram_copies.log", "w"))

local function regs()
  local t = {}
  for k = 0, 3 do t[#t + 1] = string.format("%08X", emu.getregister("ARM9 r" .. k)) end
  return table.concat(t, ";")
end

local function hook(tag, address, name, extra)
  event.on_bus_exec(function()
    local now = emu.framecount()
    if now < FROM or now > TO then return end
    log:write(tag, ";", now, ";", memory.read_u16_le(0x04000006, BUS), ";", extra(), "\n")
    log:flush()
  end, address, name)
end

hook("L", 0x0203E7B0, "CopyLargeQueued", regs)
hook("F", 0x0203E6D0, "CopyLargeFlush", function()
  return string.format("%X", memory.read_u32_le(0x020E11F0, BUS))
end)
hook("Q", 0x0203E6B4, "CopyQueued", regs)

-- HADRON_COPY_NEXT (2026-12-12) : la suite quand HADRON_NEXT désigne le lanceur (teleport_draw.sh,
-- HADRON_DRAW_NEXT=vram_copies.lua HADRON_COPY_NEXT=npc_one_hp.lua).
dofile("C:/hadron/tools/bizhawk-lua/"
  .. (os.getenv("HADRON_COPY_NEXT") or os.getenv("HADRON_NEXT") or "screens.lua"))
