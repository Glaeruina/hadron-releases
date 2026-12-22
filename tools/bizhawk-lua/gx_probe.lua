-- Phase 7, sous-étape 2, palier 2 (EXP-019, relevé 11) : ce que la NitroSystem envoie à la
-- puce géométrique pendant le calcul de la pose de notre Robo. ROM USA.
--
-- Image : on écoute la conversation entre la bibliothèque 3D et la calculatrice de la DS.
-- C'est pose_probe.lua (mêmes lignes P, R, A, J, L, M, K), plus les lignes G, B et F
-- (voir l'en-tête de pose_probe.lua), sur un parcours plus court : repos, marche, tir.
--
-- Sortie : traces/gx_probe.log
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --fullscreen --lua=...\gx_probe.lua ...\rom\cra-usa.nds

GX_TRACE = true
OUT_OVERRIDE = "C:/hadron/traces/gx_probe.log"
SEQUENCE_OVERRIDE = {
  { "repos", {}, 10 },
  { "marche", { Down = true }, 20 }, { "repos", {}, 6 },
  { "B", { B = true }, 2 }, { "tir", {}, 30 },
}
dofile("C:/hadron/tools/bizhawk-lua/pose_probe.lua")
