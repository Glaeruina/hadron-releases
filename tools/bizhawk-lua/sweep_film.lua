-- EXP-037 (validation de la Phase 8) : le balayage de toutes les fiches. ROM USA.
--
-- Image : on habille le Robo de chaque pièce du jeu, l'une après l'autre, et on filme le même
-- petit parcours à chaque fois ; Hadron rejoue ensuite chaque film et compare au bit près
-- (crates/hadron-client/tests/pickup_film.rs, test du balayage).
--
-- La liste des fiches vient de nos outils :
--   cargo run -p hadron-cli -- sheets rom/cra-usa.nds body gun bomb pod leg > traces/bizhawk/sweep.txt
-- Tout le reste (scènes, films types, sortie traces/sweep/<famille>_<fiche>.log) est dans
-- pickup_film.lua (mode balayage). Variables facultatives, à poser avant ce fichier :
-- SWEEP_ONLY = { "gun;gun002", … } (quelques fiches seulement), SWEEP_LIST (autre liste).
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --fullscreen --lua=...\sweep_film.lua ...\rom\cra-usa.nds

SWEEP_LIST = SWEEP_LIST or "C:/hadron/traces/bizhawk/sweep.txt"
dofile("C:/hadron/tools/bizhawk-lua/pickup_film.lua")
