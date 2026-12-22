-- Phase 10, 10.4 (EXP-062) : l'arène de test contre l'IA du jeu. launch_film.lua depuis le menu
-- du garage (combat-depart.State) : R ouvre l'arène de test (pas de cube, graine 0), puis la
-- scène « combat » (ou HADRON_SCENE) ; lignes AI, pistolets, pods, bombes, comme ai_launch.lua.
-- ROM USA. Lancé par l'assistant.
--
-- Sans variable : le profil de l'arène de test (try001) → traces/arena_test_ai_combat.log.
-- HADRON_PROFILE=<fiche commander> : l'adversaire prend ce profil (LAUNCH_FILM_PROFILE, échangé
-- à l'entrée d'AiBrainsCreate, comme coverage.lua, EXP-059)
--   → traces/arena_test_ai_<scène>_<fiche>.log.

LAUNCH_FILM_AI = true
LAUNCH_FILM_GUN = true
LAUNCH_FILM_POD = true
LAUNCH_FILM_STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
LAUNCH_FILM_START_KEY = "R"
local scene = os.getenv("HADRON_SCENE") or "combat"
local profile = os.getenv("HADRON_PROFILE")
LAUNCH_FILM_SCENES = { scene }
LAUNCH_FILM_PROFILE = profile
LAUNCH_FILM_OUT = "arena_test_ai_" .. scene .. (profile and ("_" .. profile) or "") .. ".log"
dofile("C:/hadron/tools/bizhawk-lua/launch_film.lua")
