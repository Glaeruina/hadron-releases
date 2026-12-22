-- Le serveur de relevés : BizHawk reste ouvert entre deux relevés (idée du développeur,
-- 2026-11-15). Au lieu de relancer l'émulateur pour chaque script, on lance BizHawk UNE fois
-- avec ce script ; il attend, émulateur en pause, qu'on lui demande un relevé.
--
-- Image : un projectionniste qui attend dans sa cabine. On lui glisse un papier (« passe tel
-- film ») ; il le passe, range la bobine, note « fini » sur un autre papier, et attend le
-- suivant.
--
-- Protocole (fichiers dans traces/bizhawk/, jamais versionnés) :
--   cmd.txt   écrit par l'assistant : « numéro;chemin du script » (ou « numéro;quit »)
--   done.txt  écrit par le serveur : « numéro;ok » ou « numéro;erreur : message »
-- Le serveur n'agit que quand le numéro change : pas besoin d'effacer les fichiers.
--
-- Chaque script s'exécute comme s'il était lancé seul : il recharge sa sauvegarde d'état,
-- pose ses guets, écrit sa trace et finit par client.exit(). Ici, client.exit() termine
-- seulement le relevé ; les guets qu'il a posés sont retirés ensuite.
--
-- Lancement (par l'assistant, une seule fois) :
--   EmuHawk.exe --lua=C:\hadron\tools\bizhawk-lua\server.lua C:\hadron\rom\cra-usa.nds

local DIR = "C:/hadron/traces/bizhawk/"
local CMD = DIR .. "cmd.txt"
local DONE = DIR .. "done.txt"
local FINISHED = "__releve_fini__"

-- Les guets posés par un relevé : on note leur identifiant pour les retirer après.
local hooks = {}
for _, name in ipairs({ "on_bus_exec", "on_bus_write", "on_bus_read", "onframeend",
  "onframestart" }) do
  local register = event[name]
  if register then
    event[name] = function(...)
      local id = register(...)
      hooks[#hooks + 1] = id
      return id
    end
  end
end

-- client.exit() : fin du relevé, pas de l'émulateur.
local really_exit = client.exit
client.exit = function() error(FINISHED, 0) end

-- Les réglages qu'un script passe à un autre (walk_trace.lua et ses variantes) : remis à
-- zéro avant chaque relevé, pour qu'un relevé n'hérite pas du précédent.
local OVERRIDES = { "OUT_OVERRIDE", "SEQUENCE_OVERRIDE", "STATE_OVERRIDE", "SKIP_LAUNCH",
  "SETUP_OVERRIDE", "LEG_OVERRIDE", "FILM_TRACE" }

local function read_line(path)
  local f = io.open(path, "r")
  if not f then return nil end
  local line = f:read("*l")
  f:close()
  return line
end

local function write_line(path, text)
  local f = assert(io.open(path, "w"))
  f:write(text, "\n")
  f:close()
end

-- Le numéro déjà présent au démarrage n'est pas une demande.
local last = (read_line(CMD) or ""):match("^(%d+);")
write_line(DONE, (last or "0") .. ";prêt")

client.pause()
while true do
  local line = read_line(CMD) or ""
  local id, what = line:match("^(%d+);(.*)$")
  if id and id ~= last then
    last = id
    if what == "quit" then
      write_line(DONE, id .. ";ok")
      really_exit()
    end
    for _, name in ipairs(OVERRIDES) do _G[name] = nil end
    client.unpause()
    local ok, err = pcall(dofile, what)
    for _, hook in ipairs(hooks) do event.unregisterbyid(hook) end
    hooks = {}
    client.pause()
    if ok or err == FINISHED then
      write_line(DONE, id .. ";ok")
    else
      write_line(DONE, id .. ";erreur : " .. tostring(err))
    end
  end
  -- En pause, emu.yield() laisse vivre la fenêtre sans faire avancer le jeu.
  emu.yield()
end
