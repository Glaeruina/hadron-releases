-- Intermède « ménage et optimisation », palier 6, pas 4 : combien coûte un crochet
-- d'exécution ? La carte de couverture (quelles fonctions s'exécutent dans chaque scène)
-- en dépend : un crochet par début de fonction, ou un seul crochet sur toutes les
-- instructions (event.on_bus_exec_any, s'il existe).
--
-- Mesure : depuis la même sauvegarde d'état (le garage), 300 images avec 0, 1, 10, 100 puis
-- 1 000 crochets posés sur les premières fonctions du programme principal ; puis 60 images
-- avec un crochet sur toutes les instructions. Pour chaque essai : la durée (temps processeur
-- de l'émulateur, os.clock) et le nombre de fonctions touchées.
--
-- Entrée : traces/coverage/main_funcs.lua (les débuts de fonctions du désassemblage de dsd).
-- Sortie : traces/coverage/hook_cost.log. Lancement (par l'assistant) :
--   EmuHawk.exe --lua=C:/hadron/tools/bizhawk-lua/hook_cost.lua <rom>

local DIR = "C:/hadron/traces/coverage/"
local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local log = assert(io.open(DIR .. "hook_cost.log", "w"))
local function write(text)
  log:write(text, "\n")
  log:flush()
end

-- Un essai : `setup` pose les crochets et rend leurs numéros ; on joue `frames` images.
local function trial(label, frames, setup)
  assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
  local hit = {}
  local ids = setup(hit)
  local start = os.clock()
  for _ = 1, frames do
    emu.frameadvance()
  end
  local seconds = os.clock() - start
  local touched = 0
  for _ in pairs(hit) do touched = touched + 1 end
  for _, id in ipairs(ids) do event.unregisterbyid(id) end
  write(string.format("%s;images=%d;secondes=%.2f;images/s=%.1f;touchées=%d",
    label, frames, seconds, frames / seconds, touched))
end

local function run()
  pcall(client.speedmode, 6400) -- au plus vite : la durée mesure l'émulation, pas l'horloge
  local funcs = dofile(DIR .. "main_funcs.lua")
  write("fonctions disponibles;" .. #funcs)
  for _, n in ipairs({ 0, 1, 10, 100, 1000 }) do
    trial("crochets=" .. n, 300, function(hit)
      local ids = {}
      for i = 1, n do
        local address = funcs[i]
        ids[#ids + 1] = event.on_bus_exec(function() hit[address] = true end, address, "cout" .. i)
      end
      return ids
    end)
  end
  if event.on_bus_exec_any then
    trial("toutes les instructions", 60, function(hit)
      return { event.on_bus_exec_any(function(address) hit[address] = true end, "cout_tout") }
    end)
  else
    write("event.on_bus_exec_any absent")
  end
end

local ok, err = pcall(run)
if not ok then write("ERREUR;" .. tostring(err)) end
log:close()
pcall(client.speedmode, 100) -- BizHawk l'enregistre en quittant : la vitesse normale
client.exit()
