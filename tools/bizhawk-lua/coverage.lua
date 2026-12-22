-- Intermède, palier 6, pas 4 : une scène pour la carte de couverture. L'outil externe
-- HadronCoverage (tools/bizhawk-coverage) relève les adresses exécutées ; ce script ne fait
-- que jouer la scène : avancer (touches comprises), chronométrer, fermer. La sauvegarde
-- d'état de départ est chargée par BizHawk au lancement (--load-state), avant toute image :
-- le démarrage du jeu ne se mêle pas à la scène.
--
-- Variables d'environnement (posées par la commande de lancement) :
--   HADRON_FRAMES   le nombre d'images à jouer (600 par défaut) ;
--   HADRON_COVERAGE le préfixe des sorties (lu aussi par l'outil) : <préfixe>.log (outil),
--                   <préfixe>.time (ce script : images, secondes, images par seconde).
--   HADRON_KEYS     facultatif : un fichier de touches, une ligne « image;touches » par
--                   changement (« 120;A », « 130; » pour tout relâcher) ; sans lui, rien n'est
--                   appuyé.
--   HADRON_PROFILE  facultatif (Phase 10, sous-étape 0) : le nom d'une fiche perform/commander
--                   (« freHFA ») donné à l'adversaire à la place du sien. Écrit dans la fiche de
--                   match (match + 0x10 + 8, robo 1, EXP-058) à l'entrée d'AiBrainsCreate, qui
--                   la charge juste après ; l'échange est noté dans <préfixe>.time.
-- Lancement (par l'assistant) : voir tools/bizhawk-coverage/README.md.

local frames = tonumber(os.getenv("HADRON_FRAMES") or "600")
local prefix = assert(os.getenv("HADRON_COVERAGE"), "HADRON_COVERAGE absente")
local keys_path = os.getenv("HADRON_KEYS")
local profile = os.getenv("HADRON_PROFILE")
local swaps = {}

if profile then
  assert(#profile <= 7, "HADRON_PROFILE : 7 caractères au plus (8 octets avec le zéro final)")
  local BUS = "ARM9 System Bus"
  event.on_bus_exec(function()
    -- r0 = le combat (Fight) ; Fight + 0x9420 = la fiche de match.
    local slot = memory.read_u32_le(emu.getregister("ARM9 r0") + 0x9420, BUS) + 0x10 + 8
    local old = {}
    for k = 0, 7 do
      local b = memory.read_u8(slot + k, BUS)
      if b ~= 0 then old[#old + 1] = string.char(b) end
      memory.write_u8(slot + k, k < #profile and profile:byte(k + 1) or 0, BUS)
    end
    swaps[#swaps + 1] = string.format("echange=%d:%s>%s", emu.framecount(), table.concat(old), profile)
  end, 0x02104C30, "AiBrainsCreate")
end

local function read_keys(path)
  local changes = {}
  for line in io.lines(path) do
    local frame, list = line:match("^(%d+);(.*)$")
    if frame then
      local held = {}
      for key in list:gmatch("[^,%s]+") do held[key] = true end
      changes[tonumber(frame)] = held
    end
  end
  return changes
end

local function run()
  local changes = keys_path and read_keys(keys_path) or {}
  pcall(client.speedmode, 6400) -- au plus vite : la durée mesure l'émulation
  local held = {}
  local start = os.clock()
  for i = 1, frames do
    held = changes[i] or held
    joypad.set(held)
    emu.frameadvance()
  end
  local seconds = os.clock() - start
  local out = assert(io.open(prefix .. ".time", "w"))
  out:write(string.format("images=%d;secondes=%.2f;images/s=%.1f", frames, seconds, frames / seconds))
  for _, s in ipairs(swaps) do out:write(";", s) end
  out:write("\n")
  out:close()
end

local ok, err = pcall(run)
if not ok then
  local out = io.open(prefix .. ".time", "w")
  if out then out:write("ERREUR;" .. tostring(err) .. "\n") out:close() end
end
-- BizHawk enregistre la vitesse dans config.ini en quittant : on remet la normale (100 %),
-- sinon il s'ouvrirait ensuite à 6 400 % pour le développeur.
pcall(client.speedmode, 100)
client.exit()
