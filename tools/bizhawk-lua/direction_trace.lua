-- Phase 5, EXP-017 (relevé 13) : de la croix à la direction de marche, pour la reproduire au
-- bit près dans `hadron-sim`. Sans personne devant. ROM USA.
--
-- Départ : combat-depart.State (menu du garage) ; R ouvre l'arène de test.
--
-- Guets (ov2) :
--   0x020F4F8C  WishDirectionFromPad(S, cam, sortie) : à l'entrée, croix tenue (u16 S+0x3AC0)
--               et angle de la caméra (u16 cam+0x72) ;
--   0x020F503C  sa fin (les deux chemins y passent) : r4 = numéro de croix, r5 = sortie ;
--   0x020F52FC  début du virage dans UpdateRobo (r9 = S, r7 = réglages, [sp+0x14] = adresse de
--               la direction voulue) ;
--   0x020F5464  point de rencontre après le virage ([sp+0x38] = drapeau).
--
-- Sortie : traces/direction_trace.log (décimaux signés) :
--   W;image;S;croix;angle caméra;sortie − S;=;numéro;sortie.x;sortie.y;sortie.z
--   T;image;S;voulue(3);direction(3);vitesse;seuil u16 [r7+8];virage max s16 S+0x3A04;
--     facteur S+0x3A00;=;direction(3);vitesse;drapeau
--   G;image;S;drapeau;voulue(3);vitesse;vitesse max S+0x39F8;accélération S+0x3A00;=;vitesse
--     (relevé 14 : vitesse au sol, de 0x020F5464 à 0x020F54F0)
--
-- Lancement (par l'assistant) :
--   EmuHawk.exe --fullscreen --lua=...\direction_trace.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/direction_trace.log"
local BUS = "ARM9 System Bus"

local U, D, L, R = { Up = true }, { Down = true }, { Left = true }, { Right = true }
local SEQUENCE = {
  { {}, 30 },
  -- Départ, demi-tour brusque, quart de tour, arrêt puis reprise lente.
  { U, 60 }, { D, 30 }, { R, 30 }, { {}, 12 }, { L, 4 }, { {}, 20 }, { L, 30 },
  -- Petits virages : huit directions, 10 images chacune, deux tours.
  { U, 10 }, { { Up = true, Right = true }, 10 }, { R, 10 }, { { Down = true, Right = true }, 10 },
  { D, 10 }, { { Down = true, Left = true }, 10 }, { L, 10 }, { { Up = true, Left = true }, 10 },
  { U, 10 }, { { Up = true, Right = true }, 10 }, { R, 10 }, { { Down = true, Right = true }, 10 },
  { D, 10 }, { { Down = true, Left = true }, 10 }, { L, 10 }, { { Up = true, Left = true }, 10 },
  -- Une direction tenue pendant que la caméra tourne.
  { R, 240 },
  -- Combinaisons « impossibles » sur une vraie croix (si BizHawk les laisse passer).
  { { Left = true, Right = true }, 20 }, { { Left = true, Right = true, Up = true }, 20 },
  { { Up = true, Down = true }, 20 },
  -- Saut avec direction, puis demi-tours répétés.
  { { Up = true, A = true }, 20 }, { U, 40 }, { D, 20 }, { U, 20 }, { D, 20 }, { {}, 60 },
}

local log = assert(io.open(OUT, "w"))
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

local wish = {}
event.on_bus_exec(function()
  local s, cam, out = reg(0), reg(1), reg(2)
  wish[s] = table.concat({ s, memory.read_u16_le(s + 0x3AC0, BUS),
    memory.read_u16_le(cam + 0x72, BUS), s32(out - s) }, ";")
end, 0x020F4F8C, "WishIn")
event.on_bus_exec(function()
  -- r0 n'est plus S ici : on retrouve S par l'adresse de sortie (r5) et le décalage noté.
  for s, text in pairs(wish) do
    local offset = tonumber(text:match(";(-?%d+)$"))
    if s + offset == reg(5) then
      log:write("W;", emu.framecount(), ";", text, ";=;", reg(4) & 0xFFFF, ";", vec(reg(5)), "\n")
      wish[s] = nil
      return
    end
  end
end, 0x020F503C, "WishOut")

local turn = nil
event.on_bus_exec(function()
  local s, r7, sp = reg(9), reg(7), reg(13)
  turn = {
    s = s,
    text = table.concat({ s, vec(u32(sp + 0x14)), vec(s + 0x94), s32(u32(s + 0x68)),
      memory.read_u16_le(r7 + 8, BUS), memory.read_s16_le(s + 0x3A04, BUS),
      s32(u32(s + 0x3A00)) }, ";"),
  }
end, 0x020F52FC, "TurnIn")
event.on_bus_exec(function()
  if turn == nil or reg(9) ~= turn.s then return end
  local s = turn.s
  log:write("T;", emu.framecount(), ";", turn.text, ";=;", vec(s + 0x94), ";", s32(u32(s + 0x68)),
    ";", s32(u32(reg(13) + 0x38)), "\n")
  turn = nil
end, 0x020F5464, "TurnOut")

-- Relevé 14 : la vitesse au sol, juste après le virage.
local ground = nil
event.on_bus_exec(function()
  local s, sp = reg(9), reg(13)
  ground = {
    s = s,
    text = table.concat({ s, s32(u32(sp + 0x38)), vec(u32(sp + 0x14)), s32(u32(s + 0x68)),
      s32(u32(s + 0x39F8)), s32(u32(s + 0x3A00)) }, ";"),
  }
end, 0x020F5464, "GroundIn")
event.on_bus_exec(function()
  if ground == nil or reg(9) ~= ground.s then return end
  log:write("G;", emu.framecount(), ";", ground.text, ";=;", s32(u32(ground.s + 0x68)), "\n")
  ground = nil
end, 0x020F54F0, "GroundOut")

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
joypad.set({ R = true })
emu.frameadvance()
joypad.set({ R = true })
emu.frameadvance()
for _ = 1, 600 do emu.frameadvance() end
for _, move in ipairs(SEQUENCE) do
  for _ = 1, move[2] do
    joypad.set(move[1])
    emu.frameadvance()
  end
end
log:close()
client.exit()
