-- EXP-036, relevé 27 : le nom SP_03 pour notre Robo du vrai combat, dans les cases où
-- find_body_name.lua a trouvé "SP_07" (vrai-combat-depart.State). Fichier partagé par
-- lava_steady.lua, pillar_sp03.lua, hits_sp03.lua : à charger avant launch_film.lua.
LAUNCH_FILM_BODY = "SP_03"
LAUNCH_FILM_BODY_AT = {
  0x020B733C, 0x020B7344, 0x020BB45C, 0x020BB4D0, 0x020BB52C, 0x020BB56C, 0x020BB5AC,
  0x020CC014, 0x020CC3E4, 0x020CC7B4, 0x020CCB84, 0x020CCF54, 0x020CD324, 0x020CD6F4,
  0x020CDAC4, 0x020CDE94,
}
