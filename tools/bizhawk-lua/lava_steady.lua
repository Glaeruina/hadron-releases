-- Phase 8, sous-étape 6 (EXP-036, relevé 26) : un corps « stable » dans la lave. `SP_03` est
-- le seul corps à body + 0x1FA = 1 : d'après le code, ses deux lectures du drapeau dmg sont
-- sautées (0x020F8D64, 0x020F965C) : il ne devrait jamais recevoir de coup de lave. Scène
-- « lave » de launch_film.lua dans stage009, notre Robo en SP_03 (equip_body.lua) posé au
-- milieu de la fosse, IA adverse muette. ROM USA. Lancé par l'assistant.
--
-- Sortie : traces/launch_film_stage009_lave_sp03.log

LAUNCH_FILM_ARENAS = { "stage009" }
LAUNCH_FILM_SCENES = { "lave" }
LAUNCH_FILM_SUFFIX = "_lave_sp03"
LAUNCH_FILM_BODY = "SP_03"
-- Les cases où find_body_name.lua a trouvé "SP_07" dans vrai-combat-depart.State.
LAUNCH_FILM_BODY_AT = {
  0x020B733C, 0x020B7344, 0x020BB45C, 0x020BB4D0, 0x020BB52C, 0x020BB56C, 0x020BB5AC,
  0x020CC014, 0x020CC3E4, 0x020CC7B4, 0x020CCB84, 0x020CCF54, 0x020CD324, 0x020CD6F4,
  0x020CDAC4, 0x020CDE94,
}
LAUNCH_FILM_PLACE = { 276480, -8192 + 410, -276480 }
LAUNCH_FILM_FRAMES = 440
LAUNCH_FILM_MUTE = true
dofile("C:/hadron/tools/bizhawk-lua/launch_film.lua")
