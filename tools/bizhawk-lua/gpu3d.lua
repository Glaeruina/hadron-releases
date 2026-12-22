-- Phase 9, EXP-038 : l'appel du lecteur gpu3d_read.py, commun à vertex_probe.lua et à
-- l'option VERTICES de pickup_film.lua.
--
-- Image : le script Lua ne voit pas l'objet GPU3D de melonDS ; il demande à un petit programme
-- Python de le lire dans la mémoire du processus EmuHawk.exe. os.execute est bloquant :
-- pendant que Python lit, l'émulateur ne bouge pas, et rien du jeu n'est touché.
--
-- Usage : dofile ce fichier, puis gpu3d_read(mode, journal, étiquette, erreurs[, dossier])
--   mode      "dump" (lignes F, L, Y, W), "head" (F et L), "find" ou "full" (dump, plus les
--             lignes R et V et la mémoire vidéo écrite dans dossier ; voir gpu3d_read.py) ;
--   journal   chemin du journal où Python AJOUTE ses lignes (barres / ou \ acceptées) ;
--   étiquette 2ᵉ champ de chaque ligne écrite par Python (d'habitude emu.framecount()) ;
--   erreurs   chemin du fichier où vont la sortie et les erreurs de Python (ajoutées).
-- Rend vrai si Python a fini sans erreur. Le journal doit être fermé côté Lua pendant l'appel
-- (Python l'ouvre en ajout) : le rouvrir à chaque écriture.
-- Python : C:\Python315\python.exe, ou la variable VERTEX_PYTHON posée avant le dofile.
--
-- Mode serveur (à préférer dès qu'il y a plus de quelques relevés) : poser avant le dofile
-- GPU3D_SERVER = "C:/hadron/traces/bizhawk/gpu3d" (un dossier ; créé s'il
-- manque). Image : au lieu d'appeler un lecteur (une console qui s'ouvre) à chaque relevé,
-- on lance UN lecteur caché au premier appel, puis on lui laisse un mot dans une boîte aux
-- lettres (request.txt) et on relit sa réponse (done.txt) en boucle jusqu'à ce qu'elle
-- arrive : l'émulateur reste arrêté pendant la lecture, comme avec os.execute.
--   - au premier appel : une seule console brève (cmd.exe qui crée le dossier et lance
--     pythonw.exe, sans fenêtre, par « start /b ») ; Python : GPU3D_PYTHONW, sinon
--     pythonw.exe à côté du python.exe ci-dessus ;
--   - formats de request.txt, done.txt et state.txt : en tête de serve() dans gpu3d_read.py ;
--   - attente d'une réponse : GPU3D_TIMEOUT secondes au plus (défaut 60 ; le mode « find »
--     parcourt tout le bloc mémoire de melonDS), puis faux, et le prochain appel relance un
--     serveur ;
--   - le serveur s'arrête seul quand EmuHawk se ferme ou après 10 minutes sans demande (le
--     prochain appel en relance alors un) ; gpu3d_stop() l'arrête tout de suite : à appeler
--     à la fin du relevé ;
--   - un serveur resté d'un relevé précédent s'arrête de lui-même à la première demande du
--     nouveau (autre numéro de session).
--   - plusieurs EmuHawk en parallèle : un dossier GPU3D_SERVER par instance, et GPU3D_MATCH =
--     un mot propre à la ligne de commande de l'instance (le nom de son script --lua) ; sans
--     lui, le serveur refuse s'il trouve plusieurs EmuHawk.
-- Sans GPU3D_SERVER, rien ne change : un os.execute par appel.

local GPU3D_PYTHON = VERTEX_PYTHON or "C:\\Python315\\python.exe"
local GPU3D_READER = "C:\\hadron\\tools\\bizhawk-lua\\gpu3d_read.py"

local function windows(path) return (tostring(path):gsub("/", "\\")) end

-- Le serveur en cours : sa session (nil = pas lancé) et le numéro de la dernière demande.
local server = { session = nil, number = 0 }

local function server_dir() return (GPU3D_SERVER:gsub("[/\\]+$", "")) end

local function first_line(path)
  local f = io.open(path, "r")
  if not f then return nil end
  local line = f:read("l")
  f:close()
  return line
end

-- Vrai si state.txt dit que NOTRE serveur s'est arrêté (« session;arrêté;raison »).
local function server_stopped(dir)
  local line = first_line(dir .. "/state.txt")
  if not line then return false end
  local who, what = line:match("^([^;]*);([^;]*)")
  return who == server.session and what ~= "actif"
end

local function server_start(dir)
  -- Les mots d'un relevé précédent ne doivent pas être pris pour ceux de celui-ci.
  os.remove(dir .. "/request.txt")
  os.remove(dir .. "/done.txt")
  os.remove(dir .. "/state.txt")
  -- Session : l'heure (secondes), puis les millisecondes d'os.clock(), qui croissent dans
  -- le même EmuHawk : une session plus récente donne un plus grand nombre (gpu3d_read.py
  -- ignore les mots d'une session plus ancienne, et s'efface devant une plus récente).
  server.session = string.format("%d%06d", os.time(), math.floor(os.clock() * 1000) % 1000000)
  server.number = 0
  local pythonw = GPU3D_PYTHONW or (GPU3D_PYTHON:gsub("python%.exe$", "pythonw.exe"))
  local wdir = windows(dir)
  -- Une seule ligne cmd.exe : créer le dossier (erreur tue s'il existe), puis lancer le
  -- serveur sans attendre (« start » rend la main tout de suite ; « /b » : sans nouvelle
  -- console). Paire de guillemets de plus autour de la ligne : cmd.exe l'enlève.
  -- GPU3D_MATCH (plusieurs EmuHawk en parallèle, EXP-046) : un mot de la ligne de commande
  -- de CET EmuHawk (le nom de son script --lua, propre à chaque instance), sans espace ni
  -- guillemet ; le serveur lit alors celui-là et pas les autres.
  local match = GPU3D_MATCH and string.format(' "%s"', GPU3D_MATCH) or ""
  os.execute(string.format('"mkdir "%s" 2>nul & start "" /b "%s" -I "%s" serve "%s" %s%s"',
    wdir, pythonw, GPU3D_READER, wdir, server.session, match))
end

-- Une demande au serveur ; rend vrai si sa réponse est « ok ».
local function server_call(dir, fields)
  server.number = server.number + 1
  local number = tostring(server.number)
  local line = table.concat({ number, server.session, table.unpack(fields) }, ";") .. ";fin\n"
  local deadline = os.clock() + (GPU3D_TIMEOUT or 60)
  -- Écrit en place : le serveur ignore une ligne lue à moitié (sans « ;fin »). io.open peut
  -- échouer un instant si le serveur relit le fichier : on réessaie.
  local written = false
  repeat
    local f = io.open(dir .. "/request.txt", "w")
    if f then
      f:write(line)
      f:close()
      written = true
    end
  until written or os.clock() > deadline
  -- Pas de pause en Lua : on relit la réponse en boucle jusqu'à la bonne (même numéro, même
  -- session).
  local want = number .. ";" .. server.session .. ";"
  while written and os.clock() <= deadline do
    local got = first_line(dir .. "/done.txt")
    if got and got:sub(1, #want) == want then
      return got:sub(#want + 1) == "ok"
    end
  end
  server.session = nil -- serveur muet : le prochain appel en lance un autre
  return false
end

function gpu3d_read(mode, log_path, tag, err_path, folder)
  if GPU3D_SERVER then
    local dir = server_dir()
    if server.session == nil or server_stopped(dir) then server_start(dir) end
    return server_call(dir, { mode, tostring(log_path), tostring(tag), tostring(err_path),
      folder and tostring(folder) or "" })
  end
  -- cmd.exe enlève la première et la dernière guillemet : la ligne entière est entourée d'une
  -- paire de plus. folder : 5ᵉ argument facultatif, le dossier du mode « full ».
  local extra = folder and string.format(' "%s"', windows(folder):gsub("\\$", "")) or ""
  local cmd = string.format('""%s" -I "%s" %s "%s" %s%s >> "%s" 2>&1"',
    GPU3D_PYTHON, GPU3D_READER, mode, windows(log_path), tostring(tag), extra,
    windows(err_path))
  return os.execute(cmd) and true or false
end

-- Arrête le serveur (demande « quit »), s'il tourne. Sans GPU3D_SERVER : ne fait rien.
function gpu3d_stop()
  if not GPU3D_SERVER or server.session == nil then return end
  local dir = server_dir()
  if not server_stopped(dir) then server_call(dir, { "quit", "", "", "", "" }) end
  server.session = nil
end
