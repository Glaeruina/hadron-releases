-- EXP-015, partie B : relever chaque tirage du générateur aléatoire du jeu, pour en faire les
-- vecteurs de test de notre version Rust. ROM USA.
--
-- Fonctions accrochées (lues dans EXP-015, partie A ; toutes dans main, toujours chargé) :
--   0x0203FFC8  semer(graine)        : écrit l'état x, le multiplicateur et l'additif
--   0x0203FF74  tirer(max)           : fait avancer x, rend un nombre entre 0 et max-1
--   0x0203FFB8  lire_etat()          : rend x sans le changer
-- L'état est un bloc de 3 mots à 0x020C85B0 : x (+0), multiplicateur (+4), additif (+8).
--
-- Une ligne par appel, mots en HEXADÉCIMAL sur 8 chiffres (Lua 5.1 de DeSmuME ne sait pas
-- écrire proprement un nombre de 32 bits non signé avec %d) :
--   S;image;appelant;graine;=;x;mul;add      (semer)
--   R;image;appelant;max;x_avant;=;résultat;x_après   (tirer)
--   G;image;appelant;=;x                      (lire l'état)
-- « appelant » = adresse de l'instruction bl qui a appelé (lr - 4).
-- Les deux autres générateurs repérés (rand de la bibliothèque C à 0x02087FA8 et celui
-- semé à 0x0205D9E4) sont seulement COMPTÉS : on veut savoir s'ils servent en combat.
--
-- À charger dans DeSmuME (Tools > Lua Scripting > Run) AVANT de lancer un combat.

local LOG_PATH = "C:/hadron/traces/rng_trace.log"
local STATE = 0x020C85B0
local MAX_LINES = 50000

local log = io.open(LOG_PATH, "w")
local lines = 0
local counts = { S = 0, R = 0, G = 0, crand = 0, srand = 0, rand32_seed = 0 }

-- Écrit un mot de 32 bits en hexadécimal sans passer par %X (qui déborde au-delà de 2^31).
local function hex(v)
  return string.format("%04X%04X", math.floor(v / 65536), v % 65536)
end

local function caller()
  return hex(memory.getregister("r14") - 4)
end

local function write(...)
  if lines >= MAX_LINES then return end
  lines = lines + 1
  if log then log:write(table.concat({ ... }, ";"), "\n") end
end

-- semer : la graine arrive dans r0 ; on relit les 3 mots au retour (bx lr à 0x0203FFE0).
local seed = nil
memory.registerexec(0x0203FFC8, function()
  seed = { caller(), hex(memory.getregister("r0")) }
end)
memory.registerexec(0x0203FFE0, function()
  if seed == nil then return end
  counts.S = counts.S + 1
  write("S", emu.framecount(), seed[1], seed[2], "=",
    hex(memory.readdword(STATE)), hex(memory.readdword(STATE + 4)),
    hex(memory.readdword(STATE + 8)))
  seed = nil
end)

-- tirer : max dans r0 ; x lu avant ; au retour (bx lr à 0x0203FFB0) le résultat est dans r0.
local draw = nil
memory.registerexec(0x0203FF74, function()
  draw = { caller(), hex(memory.getregister("r0")), hex(memory.readdword(STATE)) }
end)
memory.registerexec(0x0203FFB0, function()
  if draw == nil then return end
  counts.R = counts.R + 1
  write("R", emu.framecount(), draw[1], draw[2], draw[3], "=",
    hex(memory.getregister("r0")), hex(memory.readdword(STATE)))
  draw = nil
end)

-- lire l'état : au retour (bx lr à 0x0203FFC0), r0 = x.
local get = nil
memory.registerexec(0x0203FFB8, function() get = caller() end)
memory.registerexec(0x0203FFC0, function()
  if get == nil then return end
  counts.G = counts.G + 1
  write("G", emu.framecount(), get, "=", hex(memory.getregister("r0")))
  get = nil
end)

-- Les autres générateurs : simple comptage.
memory.registerexec(0x02087FA8, function() counts.crand = counts.crand + 1 end)
memory.registerexec(0x02087F98, function() counts.srand = counts.srand + 1 end)
memory.registerexec(0x0205D9E4, function() counts.rand32_seed = counts.rand32_seed + 1 end)

print("rng_trace : accroches posées, journal dans " .. LOG_PATH)
local frame = 0
while true do
  emu.frameadvance()
  frame = frame + 1
  if frame % 300 == 0 then
    if log then log:flush() end
    print(string.format("semer %d, tirer %d, lire %d | rand C %d, srand C %d, graine32 %d",
      counts.S, counts.R, counts.G, counts.crand, counts.srand, counts.rand32_seed))
  end
end
