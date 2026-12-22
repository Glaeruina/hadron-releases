-- Rattrapage avant la sous-étape 7 (EXP-036, relevé 22) : les motifs de martelage jamais vus
-- (« A, B », « A tenu », « A, A, B, B ») et un DOWN loin d'un mur. mash_real.lua avec plus
-- de PV au départ (plus de DOWN avant le KO : le motif change à chaque DOWN, S + 0x58 mod 4).
-- ROM USA. Lancé par l'assistant.
--
-- Sortie : traces/mash_more.log (mêmes lignes que mash_real.lua)

MASH_OUT = "mash_more.log"
MASH_START_HP = 4000
MASH_MAX_FRAMES = 60000
dofile("C:/hadron/tools/bizhawk-lua/mash_real.lua")
