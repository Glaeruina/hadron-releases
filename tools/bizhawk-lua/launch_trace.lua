-- Phase 5 (décision du 2026-11-15) : enregistrer un début de VRAI combat complet (canon, vol,
-- face du cube, déploiement), pour la Phase 8 (lancement depuis le cube, H-030). Sans personne
-- devant. ROM USA.
--
-- Départ : vrai-combat-depart.State (dernier menu avant un vrai combat ; Start le lance).
-- Touches :
--   1. Start pendant 2 images, puis rien jusqu'à la première lecture de la manette du combat ;
--   2. gauche tenue AIM_FRAMES images : c'est la phase du canon (lectures sans pas de combat,
--      compte à rebours, « LAUNCH! » vers 530 images après Start ; premier essai, 2026-11-15) ;
--   3. rien jusqu'au départ automatique ; A martelé (2 images enfoncé / 2 relâché) seulement
--      quand le Robo du joueur est dans l'état 38 (cube posé dans l'arène : les Robos ne
--      sont visibles par FindRobo qu'à partir de l'atterrissage) ;
--   4. une fois sorti du cube : sauvegarde d'état DEPLOYED (point de départ du relevé en vrai
--      combat après le déploiement) au bout de 60 images, puis IDLE_FRAMES images sans touche.
--
-- Trace traces/launch_trace.log (hexadécimal) :
--   S;image;appelant;graine                        RandSeed
--   R;image;appelant;max;résultat;état_après         RandNext
--   K;image;tenues;appuyées;relâchées              lecture de la manette du combat
--   P;image;état_générateur                        début d'un pas de combat (CombatTick)
--   F;image;Robo;état;x;y;z;vx;vy;vz               chaque image, pour chaque Robo connu
--   M;image;Robo;80 mots (Robo + 0x000 à 0x13C)    chaque pas, pour chaque Robo connu
--   E;image;Robo;instruction;appelant;valeur       chaque écriture de l'état (Robo + 0x48)
--   N;image;Robo;corps                             un Robo vu pour la première fois
--   C;image;fichier                                capture d'écran
--   #;étiquette;image                              repères du script
--
-- Lancement (par l'assistant) :
--   EmuHawk.exe --fullscreen --lua=...\launch_trace.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/vrai-combat-depart.State"
local DEPLOYED = "C:/Emulators/BizHawk/NDS/State/vrai-combat-deploye.State"
local OUT = "C:/hadron/traces/launch_trace"
local BUS = "ARM9 System Bus"
local RAND = 0x020C85B0
local IN_CUBE = 0x26
local AIM_FRAMES, IDLE_FRAMES, SHOT_EVERY, MAX_FRAMES = 300, 600, 30, 6000

local log = assert(io.open(OUT .. ".log", "w"))
local function write(...) log:write(table.concat({ ... }, ";"), "\n") end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function u32(addr) return memory.read_u32_le(addr, BUS) end

local function read_name(addr)
  local chars = {}
  for i = 0, 15 do
    local c = memory.read_u8(addr + i, BUS)
    if c == 0 then break end
    chars[#chars + 1] = string.char(c)
  end
  return table.concat(chars)
end

-- Les Robos, dans l'ordre où on les voit ; PLAYER = celui du joueur (corps SP_07_H, EXP-013).
local robos, PLAYER = {}, nil
local function watch_state(s)
  event.on_bus_write(function(_, value)
    write("E", emu.framecount(), hex(s), hex(reg(15)), hex(reg(14)), hex(value or 0))
  end, s + 0x48, "State" .. hex(s))
end
event.on_bus_exec(function()
  local s = reg(0)
  for _, r in ipairs(robos) do if r == s then return end end
  local name = read_name(u32(s + 0x304 + 0x6C))
  robos[#robos + 1] = s
  if name == "SP_07_H" then PLAYER = s end
  write("N", emu.framecount(), hex(s), name)
  watch_state(s)
end, 0x020F4328, "FindRobo")

event.on_bus_exec(function()
  write("S", emu.framecount(), hex(reg(14) - 4), hex(reg(0)))
end, 0x0203FFC8, "RandSeed")
local draw = nil
event.on_bus_exec(function() draw = { hex(reg(14) - 4), hex(reg(0)) } end, 0x0203FF74, "RandIn")
event.on_bus_exec(function()
  if draw == nil then return end
  write("R", emu.framecount(), draw[1], draw[2], hex(reg(0)), hex(u32(RAND)))
  draw = nil
end, 0x0203FFB0, "RandOut")
local dest, pad_reads = nil, 0
event.on_bus_exec(function() dest = reg(1); pad_reads = pad_reads + 1 end, 0x02027F30, "PadIn")
event.on_bus_exec(function()
  if dest == nil then return end
  write("K", emu.framecount(), hex(memory.read_u16_le(dest + 4, BUS)),
    hex(memory.read_u16_le(dest, BUS)), hex(memory.read_u16_le(dest + 2, BUS)))
  dest = nil
end, 0x02028068, "PadOut")
event.on_bus_exec(function()
  write("P", emu.framecount(), hex(u32(RAND)))
  for _, s in ipairs(robos) do
    local w = {}
    for i = 0, 0x13C, 4 do w[#w + 1] = hex(u32(s + i)) end
    write("M", emu.framecount(), hex(s), table.concat(w, ";"))
  end
end, 0x020E9638, "Step")

local frame = 0
local function advance(buttons)
  if buttons then joypad.set(buttons) end
  emu.frameadvance()
  for _, s in ipairs(robos) do
    write("F", emu.framecount(), hex(s), hex(u32(s + 0x48)), hex(u32(s + 0x70)),
      hex(u32(s + 0x74)), hex(u32(s + 0x78)), hex(u32(s + 0x7C)), hex(u32(s + 0x80)),
      hex(u32(s + 0x84)))
  end
  if frame % SHOT_EVERY == 0 then
    local file = string.format("%s_%04d.png", OUT, frame)
    client.screenshot(file)
    write("C", emu.framecount(), file)
  end
  frame = frame + 1
end
local function player_state() return PLAYER and u32(PLAYER + 0x48) or nil end

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
write("#", "départ", emu.framecount())
advance({ Start = true })
advance({ Start = true })
while pad_reads == 0 and frame < MAX_FRAMES do advance(nil) end
write("#", "première lecture de la manette", emu.framecount())
for _ = 1, AIM_FRAMES do
  if #robos > 0 then break end
  advance({ Left = true })
end
write("#", "fin de la visée", emu.framecount())
-- Attente du départ et martèlement de A dans le cube.
local seen_cube, mash = false, 0
while frame < MAX_FRAMES do
  local state = player_state()
  if state == IN_CUBE then
    if not seen_cube then write("#", "état 38", emu.framecount()) end
    seen_cube = true
    advance((mash % 4) < 2 and { A = true } or nil)
    mash = mash + 1
  elseif seen_cube then
    break
  else
    advance(nil)
  end
end
write("#", "sorti du cube", emu.framecount(), hex(player_state() or 0))
for _ = 1, 60 do advance(nil) end
savestate.save(DEPLOYED)
write("#", "sauvegarde après déploiement", emu.framecount())
for _ = 1, IDLE_FRAMES do advance(nil) end
write("#", "fin", emu.framecount())
log:close()
client.exit()
