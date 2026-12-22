-- Phase 4, sous-étape 3 (EXP-016) : quand le combat lit-il la manette, et voit-il un appui
-- qui ne dure qu'UNE image ? ROM USA.
--
-- Lu dans le code (EXP-016, partie A) :
--   0x02027F30  lecture des touches du combat (r0 = touches d'avant, r1 = où écrire)
--               rangement : +0 appuyées depuis la dernière lecture, +2 relâchées, +4 tenues
--   0x020E9638  pas de combat (H-027), pour situer chaque lecture par rapport aux pas
--   0x020D0BC8  bloc de réglages de la manette : +0x0C mode (0 direct, 1 relecture,
--               2 direct + enregistrement), +0x24 touches coupées si non nul
--
-- Le script appuie LUI-MÊME sur TAP_BUTTON pendant 1 image toutes les PERIOD images (impair :
-- l'appui tombe tour à tour sur une image paire et impaire), 2 images une fois sur 8.
-- Commandes du jeu (glossaire) : A sauter, B pistolet, X charge, L pods, R bombe,
-- Select caméra, Start pause. Essai 1 : Select (journal input_probe_select.log).
-- Essai 2 : A, pour voir si le Robo saute seulement quand la lecture a vu l'appui ;
-- pendant cet essai, ne pas toucher à la manette (Robo immobile au sol).
--
-- Lignes du journal (mots en hexadécimal) :
--   T;image;durée                    début d'un appui du script
--   F;image;manette;KEYINPUT;pas;état;y   chaque image : touches vues par l'émulateur (bits DS),
--                                    registre matériel (actif à 0), nombre de pas de combat,
--                                    état du Robo (S + 0x48) et hauteur (S + 0x74, fx32)
--   K;image;appelant;mode;coupé;=;appuyées;relâchées;tenues    chaque lecture du combat
--   P;image;état;y                    chaque pas de combat, au moment où il commence
--
-- À charger dans DeSmuME (Tools > Lua Scripting > Run) AVANT le combat (pour trouver le Robo).

-- Noms de DeSmuME, casse comprise : "A", "B", "X", "Y", "L", "R", "start", "select", "up"…
-- Un nom mal écrit est ignoré SANS erreur : le script vérifie donc chaque appui (plus bas).
local TAP_BUTTON = "A"
local PERIOD, MAX_LINES = 81, 60000 -- 81 images : le Robo a le temps de retomber
local ONLY_BODY = "SP_07_H"          -- corps du Robo du joueur (EXP-013)
local MULT_HOOK = 0x020F4328         -- r0 = S, structure d'état d'un Robo (EXP-013)
local LOG_PATH = "C:/hadron/traces/input_probe_"
  .. string.lower(TAP_BUTTON) .. ".log"
local SETTINGS = 0x020D0BC8

local log = io.open(LOG_PATH, "w")
local lines = 0
local function hex(v) return string.format("%04X%04X", math.floor(v / 65536), v % 65536) end
local function write(...)
  if lines >= MAX_LINES then return end
  lines = lines + 1
  if log then log:write(table.concat({ ... }, ";"), "\n") end
end

-- Bits DS (ordre de KEYINPUT, puis X et Y) des noms rendus par joypad.get().
local BITS = { a = 0, b = 1, select = 2, start = 3, right = 4, left = 5, up = 6, down = 7,
  r = 8, l = 9, x = 10, y = 11 }
local function pad_mask()
  local mask = 0
  for name, down in pairs(joypad.get()) do
    local bit = BITS[string.lower(name)]
    if bit and down then mask = mask + 2 ^ bit end
  end
  return mask
end

-- Lecture du combat : on garde la destination (r1) à l'entrée, on la relit à la sortie.
local dest, who = nil, nil
memory.registerexec(0x02027F30, function()
  dest = memory.getregister("r1")
  who = hex(memory.getregister("r14") - 4)
end)
memory.registerexec(0x02028068, function()
  if dest == nil then return end
  write("K", emu.framecount(), who, hex(memory.readdword(SETTINGS + 0x0C)),
    hex(memory.readdword(SETTINGS + 0x24)), "=", hex(memory.readword(dest)),
    hex(memory.readword(dest + 2)), hex(memory.readword(dest + 4)))
  dest = nil
end)

-- Chaque pas : compté pour la ligne F, et noté sur le moment (ligne P) avec l'état et la
-- hauteur du Robo à l'ENTRÉE du pas (donc le résultat du pas précédent).
local steps = 0
local robot -- défini plus bas
memory.registerexec(0x020E9638, function()
  steps = steps + 1
  local state, y = robot()
  write("P", emu.framecount(), state, y)
end)

-- Le Robo du joueur : reconnu au nom de son corps (fiche rangée à S + 0x304 + 0x6C).
local S = nil
local function read_name(addr)
  local chars = {}
  for i = 0, 15 do
    local c = memory.readbyte(addr + i)
    if c == 0 then break end
    chars[#chars + 1] = string.char(c)
  end
  return table.concat(chars)
end
memory.registerexec(MULT_HOOK, function()
  if S ~= nil then return end
  local s = memory.getregister("r0")
  if read_name(memory.readdword(s + 0x304 + 0x6C)) == ONLY_BODY then
    S = s
    print(string.format("Robo %s trouvé : S = 0x%08X", ONLY_BODY, S))
  end
end)
robot = function()
  if S == nil then return "-", "-" end
  return hex(memory.readdword(S + 0x48)), hex(memory.readdword(S + 0x74))
end

print("input_probe : appui de " .. TAP_BUTTON .. " toutes les " .. PERIOD .. " images, journal "
  .. LOG_PATH)
local frame, taps, hold = 0, 0, 0
while true do
  -- Appui du script : joypad.set agit sur l'image qui va être émulée.
  if frame % PERIOD == 0 then
    taps = taps + 1
    hold = (taps % 8 == 0) and 2 or 1
    write("T", emu.framecount(), hold)
  end
  local pressing = hold > 0
  if pressing then
    joypad.set({ [TAP_BUTTON] = true })
    hold = hold - 1
  end
  steps = 0
  emu.frameadvance()
  local state, y = robot()
  local mask = pad_mask()
  write("F", emu.framecount(), hex(mask), hex(memory.readword(0x04000130)), steps, state, y)
  -- Alarme : l'appui du script doit se voir sur la manette de l'émulateur.
  local bit = BITS[string.lower(TAP_BUTTON)]
  if pressing and math.floor(mask / 2 ^ bit) % 2 == 0 then
    print("ATTENTION : l'appui de " .. TAP_BUTTON .. " n'apparaît pas sur la manette (nom ?)")
  end
  frame = frame + 1
  if frame % 300 == 0 then
    if log then log:flush() end
    print(string.format("%d images, %d appuis", frame, taps))
  end
end
