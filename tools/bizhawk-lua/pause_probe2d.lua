-- Phase 11, menu de pause, partie c (EXP-064) : l'état 2D complet du jeu (probe2d.lua) à
-- quelques images des scènes de pause_probe.lua : ouverture (compteur 2, 4, 5), page écrite,
-- menu stable, curseur sur Quit, confirmation (Yes, puis No), fermeture, départ.
-- Sortie : traces/pause_probe/2d/ (pause_probe.log, captures, probe2d.log, <scène>_<N>/).
-- Les dossiers traces/pause_probe/2d/<scène>_<N>/ doivent exister.
PAUSE_DIR = "C:/hadron/traces/pause_probe/2d/"
PAUSE_PROBE2D = {
  continue = { 4254, 4256, 4258, 4260, 4262, 4300, 4318, 4320, 4322, 4324, 4326 },
  quit_no = { 4320, 4344, 4348, 4352, 4356, 4380, 4410, 4430, 4440 },
  quit_yes = { 4406, 4420, 4440 },
}
dofile("C:/hadron/tools/bizhawk-lua/pause_probe.lua")
