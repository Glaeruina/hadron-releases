-- Phase 7, sous-étape 2 (EXP-019, relevé 7) : le vol des balles. ROM USA.
--
-- Image : on monte des scènes sur mesure en déplaçant les deux Robos (écriture de la
-- position S + 0x70, comme ground_trace.lua), pour faire jouer les branches du vol que le
-- relevé 5 n'a jamais parcourues :
--   A. changement de phase et mur lointain : tir depuis (−40, 30), la caisse ne gêne pas ;
--      au 10ᵉ pas de vol, l'adversaire est écarté dans un coin (la balle ne le touche pas) ;
--   B. cible derrière : même tir ; au 5ᵉ pas de vol, l'adversaire est posé derrière nous ;
--   C. canon dans le décor : on marche contre la caisse, puis on tire ;
--   D. tir en l'air : la scène A, sautée.
-- La touche contre l'adversaire est la sous-étape 3 : les scènes l'évitent.
--
-- Sortie : traces/flight_film.log
--   K;image;touches                                     lecture de la manette (fin de tour)
--   X;… / I;… / O;… / T;…                               comme shot_film.lua
--   P;image;qui (1 = nous, 2 = l'adversaire);position(3) placement d'un Robo
--   #;repère;image
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --fullscreen --lua=...\flight_film.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/flight_film.log"
local BUS = "ARM9 System Bus"
local S = 0x021C0248
local S2 = 0x021C3D14
local GUN = S + 0xD08
local RAND = 0x020C85B0

-- Positions en virgule fixe 20.12 (1,0 = 4096) ; y = 410 (0,1) : un Robo posé au sol.
local function at(x, z) return { x * 4096, 410, z * 4096 } end
local SHOOT_SPOT = at(-40, 30) -- la ligne vers (40, −4) passe à z ≈ 10 à 16 au-dessus de la caisse
local FACING = at(40, -4)      -- l'adversaire, à sa place de départ
local CORNER = at(65, -65)     -- loin de la trajectoire, hors des murets
local BEHIND = at(-70, 40)     -- derrière nous, entre le mur et le muret msh_obj2

local B, R = { B = true }, { Right = true }
-- { repère, touches, images, placement de notre Robo, placement de l'adversaire }
local SEQUENCE = {
  { "repos", {}, 30 },
  -- A : la balle naît ≈ 8 images après l'appui ; 2 + 26 images = 10ᵉ pas de vol.
  { "A placement", {}, 30, SHOOT_SPOT, FACING },
  { "A B", B, 2 }, { "A vol", {}, 26 },
  { "A adversaire écarté", {}, 160, nil, CORNER },
  -- B : 2 + 16 images = 5ᵉ pas de vol de la première balle.
  { "B placement", {}, 30, SHOOT_SPOT, FACING },
  { "B B", B, 2 }, { "B vol", {}, 16 },
  { "B adversaire derrière", {}, 170, nil, BEHIND },
  -- C : contact avec la caisse vers x = −11,2 ; le canon est ≈ 12 devant le centre.
  { "C placement", {}, 30, at(-20, 0), FACING },
  { "C marche vers la caisse", R, 20 }, { "C repos", {}, 4 },
  { "C B", B, 2 }, { "C tir", {}, 160 },
  -- D : comme A, en l'air.
  { "D placement", {}, 30, SHOOT_SPOT, FACING },
  { "D saut", { A = true }, 2 }, { "D montée", {}, 6 }, { "D B en l'air", B, 2 },
  { "D vol", {}, 26 },
  { "D adversaire écarté", {}, 220, nil, CORNER },
  { "repos", {}, 40 },
}

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function u32(addr) return memory.read_u32_le(addr, BUS) end
local function i32(addr) return s32(u32(addr)) end
local function vec(addr) return table.concat({ i32(addr), i32(addr + 4), i32(addr + 8) }, ";") end
local function append_words(out, addr, n)
  for k = 0, n - 1 do out[#out + 1] = i32(addr + 4 * k) end
end

local armed = false

-- Manette (comme les films).
local dest = nil
event.on_bus_exec(function() dest = reg(1) end, 0x02027F30, "PadIn")
event.on_bus_exec(function()
  if dest == nil then return end
  if armed then
    log:write("K;", emu.framecount(), ";", memory.read_u16_le(dest + 4, BUS), "\n")
  end
  dest = nil
end, 0x02028068, "PadOut")

-- Notre Robo à l'entrée d'UpdateRobo (format de shot_film.lua).
event.on_bus_exec(function()
  if not armed or reg(0) ~= S then return end
  log:write(table.concat({ "X", emu.framecount(), S, reg(3), vec(S + 0x70), vec(S + 0x7C),
    vec(S + 0x94), i32(S + 0x68), memory.read_u8(S + 1, BUS), i32(S + 0x48),
    memory.read_s16_le(S + 0x24, BUS), memory.read_s8(S + 4, BUS),
    memory.read_s16_le(S + 0x22, BUS) }, ";"), "\n")
end, 0x020F5050, "RoboIn")

-- Notre pistolet, à l'entrée et à la sortie d'UpdateGun (format de gun_trace.lua).
local start = nil
local function gun_line(tag)
  local out = { tag, emu.framecount(), i32(RAND) }
  append_words(out, GUN, 16)
  append_words(out, start, 3)
  append_words(out, u32(GUN + 0x2118) + 4, 3)
  append_words(out, u32(GUN + 0x2114) + 4, 3)
  for slot = 0, 9 do append_words(out, GUN + 0x134 + 0x330 * slot, 12) end
  log:write(table.concat(out, ";"), "\n")
end
local inside = false
event.on_bus_exec(function()
  if not armed or reg(0) ~= GUN then return end
  inside = true
  start = reg(1)
  gun_line("I")
end, 0x020FC664, "GunIn")
event.on_bus_exec(function()
  if not inside then return end
  gun_line("O")
  inside = false
end, 0x020FD9CC, "GunOut")
event.on_bus_exec(function()
  if not armed or reg(0) ~= GUN then return end
  log:write(table.concat({ "T", emu.framecount(), s32(reg(1)), s32(reg(2)), s32(reg(3)),
    string.format("%08X", reg(14)) }, ";"), "\n")
end, 0x020FC0D4, "GunStart")

-- Attente du combat : la caméra passe en mode 1 puis en mode 4 (comme les films).
local mode, seen_one = nil, false
event.on_bus_exec(function()
  mode = reg(1)
  if mode == 1 then seen_one = true end
end, 0x020E8E64, "Modes")

-- Pose un Robo (base `s`, numéro `who`) à la position `p`.
local function place(s, who, p)
  for i, c in ipairs(p) do
    memory.write_s32_le(s + 0x70 + 4 * (i - 1), c, BUS)
  end
  log:write("P;", emu.framecount(), ";", who, ";", table.concat(p, ";"), "\n")
end

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
joypad.set({ R = true })
emu.frameadvance()
joypad.set({ R = true })
emu.frameadvance()
local waited = 0
while not (seen_one and mode == 4) and waited < 900 do
  emu.frameadvance()
  waited = waited + 1
end
for _ = 1, 30 do emu.frameadvance() end
armed = true
log:write("#;début;", emu.framecount(), "\n")
for _, move in ipairs(SEQUENCE) do
  log:write("#;", move[1], ";", emu.framecount(), "\n")
  if move[4] then place(S, 1, move[4]) end
  if move[5] then place(S2, 2, move[5]) end
  for _ = 1, move[3] do
    joypad.set(move[2])
    emu.frameadvance()
  end
end
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
