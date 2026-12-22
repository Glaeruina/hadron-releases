-- Phase 9, sous-étape 6 (audio), EXP-057, palier 2, pas 2d2 : les sons du vrai combat, du
-- lancement à l'écran des résultats. ROM USA. Lancé par l'assistant.
--
-- Image : on rejoue des films déjà relevés (lancement, décor, fin) avec le micro des sons
-- (sound_hooks.lua) en plus. Les films eux-mêmes ne changent pas : leurs lignes doivent rester
-- identiques aux références (à comparer).
--
-- Un film par instance, choisi par SOUND_FILMS[1] (posé par parallel.py) :
--   lancement  launch_film.lua, stage001, les 5 scènes du relevé 10
--              → traces/launch_film_stage001_son.log (référence : traces/launch_film.log)
--   decor      launch_film.lua, stage016 (partition des départs et des arrêts du son 7),
--              scène « attente » de 1 500 images → traces/launch_film_stage016_son.log
--   bloc       launch_film.lua, stage014, scène « bloc » (le bloc msh_push : son 7 par
--              PushPieceStep) → traces/launch_film_stage014_son.log
--   fin        end_film.lua, ses 3 scènes, sans captures → traces/end_film/end_film_son.log
--              (référence : traces/end_film/end_film.log)
--   ko         acid_ko.lua (pas 2d5a), le vrai KO dans l'acide de stage043, jusqu'au verdict
--              → traces/launch_film_stage043_acide_son.log
-- Lignes du son : voir sound_hooks.lua.
--
-- Lancement (par l'assistant, après python -I tools/bizhawk-lua/check.py) :
--   python -I tools/bizhawk-lua/parallel.py tools/bizhawk-lua/sound_film.lua 4 lancement decor bloc fin --var SOUND_FILMS --prefix son

local which = (SOUND_FILMS or { "lancement" })[1]
local DIR = "C:/hadron/tools/bizhawk-lua/"
if which == "ko" then
  -- Pas 2d5a : le vrai KO dans l'acide (acid_ko.lua), jusqu'au verdict
  -- → traces/launch_film_stage043_acide_son.log (référence : launch_film_stage043_acide.log).
  ACID_SOUND = true
  dofile(DIR .. "acid_ko.lua")
elseif which == "fin" then
  END_SOUND = true
  END_SHOTS = false
  END_LOG = "end_film_son.log"
  dofile(DIR .. "end_film.lua")
else
  LAUNCH_FILM_SOUND = true
  LAUNCH_FILM_SUFFIX = "_son"
  if which == "decor" then
    LAUNCH_FILM_ARENAS = { "stage016" }
    LAUNCH_FILM_SCENES = { "attente" }
    LAUNCH_FILM_FRAMES = 1500
  elseif which == "bloc" then
    LAUNCH_FILM_ARENAS = { "stage014" }
    LAUNCH_FILM_SCENES = { "bloc" }
  else
    assert(which == "lancement", "film inconnu : " .. tostring(which))
  end
  dofile(DIR .. "launch_film.lua")
end
