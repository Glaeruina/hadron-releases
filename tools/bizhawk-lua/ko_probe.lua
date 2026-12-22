-- Phase 7, sous-étape 5, palier 1 (EXP-023, relevé 1) : reconnaissance du KO. ROM USA.
--
-- Image : on filme un KO avec plusieurs caméras à la fois : une sur chaque Robo, une sur
-- l'objet « combat » (le tableau de l'arbitre), et une sonnette sur les PV de l'adversaire
-- (qui vient les lire ? l'arbitre en fait partie).
--
-- Déroulé (scène « garage », par défaut) : R ouvre l'arène de test, les deux Robos sont
-- posés comme dans react_film.lua (nous en (−40, 30), l'adversaire en (−55, 5)), l'IA de
-- l'adversaire est muette (manette virtuelle effacée à chaque UpdateRobo, comme au relevé 2
-- d'EXP-022). On **écrit 60 PV** dans l'adversaire (au lieu de tirer 1 000 PV de balles),
-- puis on tire des rafales jusqu'à 0 PV et un peu au-delà, puis on ne touche plus à rien
-- pendant 30 s (une capture d'écran par seconde).
--
-- L'objet « combat » est le 6ᵉ argument d'UpdateRobo (0x020F5050) : `[sp + 0x30C]` dans son
-- corps (cadre de 0x2E4 + 0x24 = 0x308 octets), donc `[sp + 4]` à son entrée. Lu dans le
-- départ du DOWN (`0x020F86B4` : `[combat + 0x24]` = 0 → DOWN de 255 pas à 0 PV) et dans
-- les dégâts (`[combat + 0x34]` = mode de jeu).
--
-- Variante : `ko_probe_real.lua` (vrai combat) fixe les variables *_OVERRIDE, puis appelle
-- ce fichier.
--
-- Sortie : traces/ko_probe.log (ou OUT_OVERRIDE)
--   G;image;qui;adresse;octets S+0..S+11 (12);s16 S+0x16,0x18,0x22,0x24,0x26,0x28;
--     PV S+0x34;position S+0x70 (3);u32 S+0x58     un Robo à l'entrée d'UpdateRobo
--   M;image;adresse;64 mots de l'objet combat     à l'entrée de notre UpdateRobo
--   A;image;adresse                                 l'objet cmn001 (5ᵉ argument), une fois
--   P;image                                         un pas de la simulation (0x020E9638)
--   H;image;lr;cible;genre                          entrée d'AddHit
--   L;image;pc;valeur                               lecture des PV de l'adversaire (3 premières
--                                                   par instruction ; résumé à la fin : LS)
--   E;image;pc;valeur                               écriture des PV de l'adversaire
--   V;image;mode                                    changement de mode de caméra (0x020E8E64)
--   F;image;pc;lr;valeur                            écriture de la phase [combat + 0x34]
--   J;image;PV r0;PV r1;r4;r7;[r7 + 0x24]           comparaison des PV (0x020E83EC)
--   Z;image;résultat                                verdict rangé ([r7 + 0xC4], 0x020E8410)
--   #;repère;image
-- Captures : traces/ko_<scène>_<image>.png
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --fullscreen --lua=...\ko_probe.lua ...\rom\cra-usa.nds

local SCENE = SCENE_OVERRIDE or "garage"
local STATE = STATE_OVERRIDE or "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = OUT_OVERRIDE or "C:/hadron/traces/ko_probe.log"
local SHOTS = "C:/hadron/traces/ko_" .. SCENE .. "_"
local BUS = "ARM9 System Bus"
local START_HP = 60

local log = assert(io.open(OUT, "w"))
local armed = false
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function u32(addr) return memory.read_u32_le(addr, BUS) end
local function i32(addr) return s32(u32(addr)) end
local function s16(addr) return memory.read_s16_le(addr, BUS) end
local function vec(addr) return table.concat({ i32(addr), i32(addr + 4), i32(addr + 8) }, ";") end

-- Les deux Robos. Garage : adresses connues (EXP-017 à EXP-022). Vrai combat : notre
-- adresse est donnée (KNOWN_S, relevé 18 d'EXP-017), l'adversaire est le premier autre Robo
-- vu à l'entrée d'UpdateRobo.
local S = KNOWN_S or 0x021C0248
local S2 = KNOWN_S2 or 0x021C3D14
local DISCOVER = DISCOVER_OVERRIDE or false
if DISCOVER then S2 = nil end

local function robo_line(s, who)
  local out = { "G", emu.framecount(), who, hex(s) }
  for k = 0, 11 do out[#out + 1] = memory.read_u8(s + k, BUS) end
  for _, off in ipairs({ 0x16, 0x18, 0x22, 0x24, 0x26, 0x28 }) do out[#out + 1] = s16(s + off) end
  out[#out + 1] = i32(s + 0x34)
  out[#out + 1] = vec(s + 0x70)
  out[#out + 1] = i32(s + 0x58)
  log:write(table.concat(out, ";"), "\n")
end

-- Relevé 3 : sonnette d'écriture sur la phase du combat (`[combat + 0x34]`), posée à la
-- première ligne M (le combat n'est connu qu'à l'entrée d'UpdateRobo).
local phase_watched = false
local function watch_phase(c)
  phase_watched = true
  event.on_bus_write(function(_, value)
    log:write(table.concat({ "F", emu.framecount(), hex(reg(15) - 8), hex(reg(14)),
      tostring(value) }, ";"), "\n")
  end, c + 0x34, "Phase")
end

local function combat_line(c)
  if not phase_watched then watch_phase(c) end
  local out = { "M", emu.framecount(), hex(c) }
  for k = 0, 63 do out[#out + 1] = hex(u32(c + 4 * k)) end
  log:write(table.concat(out, ";"), "\n")
end

-- Sonnettes sur les PV de l'adversaire, posées une fois l'adversaire connu.
local reads = {}
local function watch_hp(foe)
  local hp = foe + 0x34
  event.on_bus_read(function()
    if not armed then return end
    local pc = reg(15) - 8
    local r = reads[pc]
    if r == nil then
      r = { count = 0, first = emu.framecount(), last = 0 }
      reads[pc] = r
    end
    r.count = r.count + 1
    r.last = emu.framecount()
    if r.count <= 3 then
      log:write("L;", emu.framecount(), ";", hex(pc), ";", i32(hp), "\n")
    end
  end, hp, "HpRead")
  event.on_bus_write(function()
    if not armed then return end
    log:write("E;", emu.framecount(), ";", hex(reg(15) - 8), "\n")
  end, hp, "HpWrite")
end
if not DISCOVER then watch_hp(S2) end

local function mute(s)
  memory.write_u16_le(s + 0x3ABC, 0, BUS)
  memory.write_u16_le(s + 0x3ABE, 0, BUS)
  memory.write_u16_le(s + 0x3AC0, 0, BUS)
end

local last_robo = 0
local cmn_seen = false
event.on_bus_exec(function()
  local s = reg(0)
  last_robo = emu.framecount()
  if DISCOVER and S2 == nil and s ~= S then
    S2 = s
    log:write("#;adversaire;", hex(s), "\n")
    watch_hp(S2)
  end
  if s == S2 then
    mute(S2)
    if armed then robo_line(S2, 2) end
    return
  end
  if s ~= S then return end
  -- Vrai combat : l'adversaire ne passe peut-être pas par ce point d'entrée (essai du
  -- 2026-11-16) ; on le fait taire aussi ici et on note son état (qui = 3).
  if S2 ~= nil then mute(S2) end
  if not armed then return end
  robo_line(S, 1)
  if S2 ~= nil then robo_line(S2, 3) end
  local sp = reg(13)
  if not cmn_seen then
    cmn_seen = true
    log:write("A;", emu.framecount(), ";", hex(u32(sp)), "\n")
  end
  combat_line(u32(sp + 4))
end, 0x020F5050, "RoboIn")

event.on_bus_exec(function()
  if armed then log:write("P;", emu.framecount(), "\n") end
end, 0x020E9638, "Step")

-- Relevé 3 : le verdict de la phase du KO (`0x020E828C`) : PV comparés (r0 = le Robo
-- d'indice [r7 + 0x24], r1 = l'autre), puis le résultat rangé dans [r7 + 0xC4].
event.on_bus_exec(function()
  log:write(table.concat({ "J", emu.framecount(), s32(reg(0)), s32(reg(1)), hex(reg(4)),
    hex(reg(7)), i32(reg(7) + 0x24) }, ";"), "\n")
end, 0x020E83EC, "Verdict")
event.on_bus_exec(function()
  log:write(table.concat({ "Z", emu.framecount(), i32(reg(7) + 0xC4) }, ";"), "\n")
end, 0x020E8410, "Result")

event.on_bus_exec(function()
  if not armed then return end
  log:write(table.concat({ "H", emu.framecount(), hex(reg(14)), hex(reg(0)), s32(reg(1)) }, ";"), "\n")
end, 0x020F13A4, "AddHit")

-- Mode de caméra : attente du combat (1 puis 4, comme les films), puis changements notés.
local mode, seen_one = nil, false
event.on_bus_exec(function()
  local m = reg(1)
  if m == 1 then seen_one = true end
  if armed and m ~= mode then log:write("V;", emu.framecount(), ";", m, "\n") end
  mode = m
end, 0x020E8E64, "Modes")

local function place(s, p)
  for i, c in ipairs(p) do memory.write_s32_le(s + 0x70 + 4 * (i - 1), c, BUS) end
end
-- Hauteur du sol de stage018 : 410 en valeur brute (comme react_film.lua).
local function at(x, z) return { math.floor(x * 4096), 410, math.floor(z * 4096) } end

local function play(name, keys, frames)
  log:write("#;", name, ";", emu.framecount(), "\n")
  for _ = 1, frames do
    joypad.set(keys)
    emu.frameadvance()
  end
end

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
if SKIP_WAIT then
  for _ = 1, 10 do emu.frameadvance() end
else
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
end
assert(S ~= nil and S2 ~= nil, "Robos introuvables")
-- Placement : au garage (stage018), comme react_film.lua ; en vrai combat (arène inconnue),
-- nous à 25 unités de l'adversaire, vers le centre de l'arène, à sa hauteur.
if not (DISCOVER or PLACE_NEAR) then
  place(S, at(-40, 30))
  place(S2, at(-55, 5))
else
  local fx, fz = i32(S2 + 0x70), i32(S2 + 0x78)
  local d = math.sqrt(fx * fx + fz * fz)
  local k = d > 0 and 25 * 4096 / d or 0
  place(S, { math.floor(fx - fx * k), i32(S2 + 0x74), math.floor(fz - fz * k) })
  log:write("#;placés;", emu.framecount(), ";", vec(S), ";", vec(S2), "\n")
end
for _ = 1, 30 do emu.frameadvance() end
memory.write_u32_le(S2 + 0x34, START_HP, BUS)
armed = true
log:write("#;début;", emu.framecount(), "\n")
client.screenshot(SHOTS .. emu.framecount() .. ".png")

-- Rafales jusqu'à 0 PV, puis 6 rafales de plus (les balles touchent-elles encore ?).
local after = 0
for i = 1, 60 do
  play("rafale " .. i, { B = true }, 2)
  play("vol " .. i, {}, 14)
  if i32(S2 + 0x34) <= 0 then after = after + 1 end
  if after >= 6 then break end
end
log:write("#;KO;", emu.framecount(), ";", i32(S2 + 0x34), "\n")

-- Repos : 30 s, une capture par seconde ; arrêt 10 s après la disparition des Robos.
local gone = nil
for f = 1, 1800 do
  joypad.set({})
  emu.frameadvance()
  if f % 60 == 0 then client.screenshot(SHOTS .. emu.framecount() .. ".png") end
  if gone == nil and emu.framecount() - last_robo > 120 then
    gone = f
    log:write("#;plus d'UpdateRobo;", emu.framecount(), "\n")
  end
  if gone ~= nil and f - gone > 600 then break end
end

for pc, r in pairs(reads) do
  log:write("LS;", hex(pc), ";", r.count, ";", r.first, ";", r.last, "\n")
end
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
