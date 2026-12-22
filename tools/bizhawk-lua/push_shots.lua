-- Phase 9, sous-étape 5 (EXP-047, palier 3, relevé 3) : le bloc qui descend de stage014
-- (msh_push) au dessin. ROM USA. Lancé par l'assistant.
--
-- Image : le même film que arena_shots.lua dans stage014, mais notre Robo posé sur le bloc
-- (0 ; 12,1 ; 0, EXP-036 relevé 10) juste avant le film : le bloc tremble puis descend
-- pendant le film.
--
-- Sortie : traces/shots/leg_leg001_stage014.log et ses captures (remplacent le film sans
-- bloc) ; comparées par crates/hadron-client/tests/arena_frames.rs (« blocs en route »).

ARENAS = { "stage014" }
ARENA_PLACE = { stage014 = { 0, 49562, 0 } }
dofile("C:/hadron/tools/bizhawk-lua/arena_shots.lua")
