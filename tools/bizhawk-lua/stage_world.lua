-- Phase 8, sous-étape 6, palier 1 (EXP-036, relevé 1) : d'autres arènes dans l'arène de test
-- du garage. Sans personne devant. ROM USA.
--
-- Image : on change l'étiquette sur la porte. Quand le garage demande la fiche « stage018 »
-- (LoadPerformFile, catégorie 12), on réécrit le nom en mémoire ; si la fiche commande le
-- reste (H-045), le jeu ouvre alors le décor et les collisions de l'autre arène.
--
-- Pour chaque arène : combat-depart.State, R, nom réécrit, attente du combat (mode de
-- caméra 4), 30 images, une capture. Relevés :
--   L;image;catégorie;nom            appel de LoadPerformFile (0x02096A20)
--   F;image;chemin                   fichier ouvert dont le chemin contient « stage » (0x0203F4FC)
--   A;image;robo;adresse             premier UpdateRobo de chaque Robo (1, puis 2)
--   P;image;robo (1 ou 2);position (3);élan (3)   deux premiers UpdateRobo de chaque Robo,
--                                    puis un sur 60
--   M;image;mode                     changement du mode de caméra (0x020E8E64)
--   H, E, T, O                       le monde des collisions, au premier balayage (format de
--                                    world_trace.lua, EXP-018)
--   #;repère;image
--
-- Sortie : traces/stage_world_<arène>.log et .png.
-- Choix des arènes : STAGE_WORLD_OVERRIDE (liste), sinon STAGES.

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/stage_world_"
local BUS = "ARM9 System Bus"
local STAGE_CATEGORY = 12

local STAGES = STAGE_WORLD_OVERRIDE or {
  "stage037", "stage005", "stage013", "stage014", "stage015", "stage027", "stage028", "stage020",
  -- Prédictions de H-048 (fiche + 0x178) : sans lancement (0), puis avec (1).
  "stage030", "stage038", "stage047", "stage033",
}

local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function u32(addr) return memory.read_u32_le(addr, BUS) end
local function vec(addr)
  return table.concat({ s32(u32(addr)), s32(u32(addr + 4)), s32(u32(addr + 8)) }, ";")
end
local function words(addr, n)
  local out = {}
  for i = 0, n - 1 do out[#out + 1] = s32(u32(addr + 4 * i)) end
  return table.concat(out, ";")
end
local function read_text(addr)
  local chars = {}
  for i = 0, 95 do
    local c = memory.read_u8(addr + i, BUS)
    if c == 0 then break end
    chars[#chars + 1] = string.char(c)
  end
  return table.concat(chars)
end
local function write_text(addr, text)
  for i = 0, #text do
    local c = (i < #text) and string.byte(text, i + 1) or 0
    memory.write_u8(addr + i, c, BUS)
  end
end

-- L'état d'une arène en cours de relevé (remis à neuf pour chacune).
local log, target, dumped, calls, robos, order = nil, nil, false, {}, {}, {}
local mode, seen_one = nil, false

local function dump_world(world)
  log:write("H;", world, ";", words(world, 32), "\n")
  local objects = {}
  for e = 0, 31 do
    local entry = world + 0x2580 + e * 0x24
    log:write("E;", e, ";", words(entry, 9), "\n")
    local count, list = u32(entry + 4), u32(entry + 8)
    if count > 0 then
      objects[u32(entry)] = true
      for k = 0, count - 1 do
        log:write("T;", e, ";", k, ";", words(list + k * 0x30, 12), "\n")
      end
    end
  end
  for obj in pairs(objects) do
    log:write("O;", obj, ";", words(world + 0x80 + obj * 0x128, 0x128 // 4), "\n")
  end
end

-- La fiche demandée : « stage018 » devient l'arène relevée (même longueur, 8 lettres).
event.on_bus_exec(function()
  if log == nil then return end
  local category, name = reg(0), read_text(reg(1))
  if category == STAGE_CATEGORY and name ~= target then
    write_text(reg(1), target)
    log:write("L;", emu.framecount(), ";", category, ";", name, " -> ", target, "\n")
  else
    log:write("L;", emu.framecount(), ";", category, ";", name, "\n")
  end
end, 0x02096A20, "LoadPerform")

event.on_bus_exec(function()
  if log == nil then return end
  local path = read_text(reg(0))
  if path:find("stage") then log:write("F;", emu.framecount(), ";", path, "\n") end
end, 0x0203F4FC, "Load")

-- Les Robos ne sont pas aux adresses du garage dans toutes les arènes (premier essai) : on
-- les reconnaît à leur adresse, dans l'ordre du premier appel (1, puis 2).
event.on_bus_exec(function()
  if log == nil then return end
  local s = reg(0)
  if robos[s] == nil then
    if #order >= 2 then return end
    order[#order + 1] = s
    robos[s] = #order
    log:write(string.format("A;%d;%d;%08X\n", emu.framecount(), #order, s))
  end
  local who = robos[s]
  calls[who] = (calls[who] or 0) + 1
  if calls[who] <= 2 or calls[who] % 60 == 0 then
    log:write(table.concat({ "P", emu.framecount(), who, vec(s + 0x70), vec(s + 0x7C) }, ";"),
      "\n")
  end
end, 0x020F5050, "RoboIn")

event.on_bus_exec(function()
  if log == nil or dumped then return end
  dump_world(reg(0))
  dumped = true
end, 0x0202EF00, "SweepIn")

event.on_bus_exec(function()
  if log ~= nil and reg(1) ~= mode then
    log:write("M;", emu.framecount(), ";", reg(1), "\n")
  end
  mode = reg(1)
  if mode == 1 then seen_one = true end
end, 0x020E8E64, "Modes")

for _, stage in ipairs(STAGES) do
  assert(#stage == 8, "nom d'arène de 8 lettres attendu : " .. stage)
  assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
  log = assert(io.open(OUT .. stage .. ".log", "w"))
  target, dumped, calls, robos, order, mode, seen_one = stage, false, {}, {}, {}, nil, false
  log:write("#;début;", emu.framecount(), "\n")
  joypad.set({ R = true })
  emu.frameadvance()
  joypad.set({ R = true })
  emu.frameadvance()
  local waited = 0
  -- Jusqu'au premier pas des deux Robos (avec le lancement depuis le cube, à leur sortie du
  -- dé : jusqu'à 1 000 images après R).
  while #order < 2 and waited < 1800 do
    emu.frameadvance()
    waited = waited + 1
  end
  log:write("#;combat;", emu.framecount(), ";attente;", waited, "\n")
  for _ = 1, 30 do emu.frameadvance() end
  client.screenshot(OUT .. stage .. ".png")
  log:write("#;fin;", emu.framecount(), "\n")
  log:close()
  log = nil
end
client.exit()
