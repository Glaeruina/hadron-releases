-- Rattrapage avant la sous-étape 7 (EXP-036, relevé 22) : mash_more.lua (plus de PV, donc
-- plus de DOWN et tous les motifs de martelage), enveloppé par la sonde de PushRobos de
-- push_real.lua (le test rejoue la poussée entre Robos). ROM USA. Lancé par l'assistant.
--
-- Sortie : traces/mash_more.log, traces/push_more.log

PUSH_OUT = "push_more.log"
PUSH_SCRIPT = "mash_more.lua"
dofile("C:/hadron/tools/bizhawk-lua/push_real.lua")
