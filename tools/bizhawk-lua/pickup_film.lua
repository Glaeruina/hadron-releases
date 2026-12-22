-- Intermède « rattrapage L0 », point 3 : les films « de ramassage ». ROM USA.
--
-- Image : quatre petits films, chacun pour une branche du jeu déjà écrite (ou supposée)
-- dans Hadron mais jamais parcourue par un relevé. Chaque scène repart de la sauvegarde
-- d'état et écrit son propre film (format de react_film.lua : IA de l'adversaire muette,
-- lignes R de l'adversaire, rejoué par hadron-client/tests/pickup_film.rs).
--
--   vue     : la caisse cache et découvre l'adversaire ; sa ligne de vue (S₂ + 0, dans les
--             lignes R) est-elle la nôtre ? Et qui calcule (u16 S + 0x1A, ligne #;ordre) ?
--   reprise : B pendant la reprise d'un saut et d'un airdash, B à plusieurs moments d'un
--             airdash (préparation, élan, fin).
--   mur     : l'adversaire près du mur gauche, nous le poussons à la marche : la poussée
--             le fait-elle entrer dans le mur (EXP-021 : « le décor ne l'arrête jamais ») ?
--   rear    : vue REAR (Select), sauts tout près de l'adversaire : la limite à 45° du mode 5.
--
-- Avant chaque film (lignes P seulement) : R ouvre l'arène de test, les deux Robos sont
-- posés, 30 images de repos.
--
-- Sortie : traces/pickup_<scène>.log
--   K, C, D, X, I, O, T, R, H, P : comme react_film.lua
--   #;ordre;u16 [S + 0x1A];u16 [S₂ + 0x1A]   au début du film
--   #;IA muette;image   #;début;image   #;<mouvement>;image   #;fin;image
--   #;départ;image;poussée=…;réacteurs=…;horloges=…;combat=n   en-tête de départ, juste avant
--             la 1re ligne C du film (start_header.lua ; intermède « ménage », palier 4)
--   Td;image   pendant le film, à chaque entrée d'ArenaAnimStep (le dessin du tour est fini)
--   sniper, sniper_mi, sniper_pres : (EXP-026) notre Robo armé de GU_SNIPER (gun005) à 140,
--             60 et 30 de l'adversaire, un tir au sol et un en l'air : la balle touche en
--             phase 2, 1, puis 0.
--   flarecan, flarecan_pres : (EXP-026) GU_FLARECAN (gun055), 5 balles en étoile par salve, à
--             140 (fin de vie des balles) et à 30 (touche).
--   dragon, dragon_caisse : (EXP-026) GU_DRAGON (gun009), balle qui reste (traînée) : contre
--             l'adversaire (60), puis contre la caisse.
--   bombe   : (EXP-028) notre Robo armé de BM_STANDARD ; lignes J et j : l'objet bombe à
--             l'entrée et à la sortie d'UpdateBomb.
--   pod, pod_air, pod_charge : (EXP-030) notre Robo armé d'un pod ; lignes U et u : l'objet
--             pod à l'entrée et à la sortie d'UpdatePod.
--   charge, charge_loin, charge_cote, charge_air : (EXP-031) l'attaque chargée (X) ; lignes
--             G;image;S+5;S+6;S+9;S+0x18;direction S+0xC4 (3);[S+0xA34] (notre attaque)
--             et M;image;12 mots de S₂ + 0x374 (sa boîte aux lettres, à l'entrée de son pas).
--   charge_sf01, charge_ws03… : (EXP-031, relevé 3) l'attaque chargée d'autres corps (champ
--             `body`, equip_body.lua).
--   fusion, fusion_air : (EXP-032, relevé 6) la Fusion pure : jauge forcée (autorisée, pleine)
--             avant le film (champ `soul`), stylet posé (`Touch`) au sol ou en plein saut.
--             Lignes K : un 4ᵉ champ, le 3ᵉ mot de la manette ([où + 8], le stylet vient de
--             toucher) ; V;image;objet jauge S + 0x2C8 (15 mots);multiplicateurs S + 0xAA0 (5)
--             à l'entrée de notre UpdateRobo.
--   sweep : (EXP-037) le balayage : avec SWEEP_LIST (chemin de la liste `famille;fiche`
--             écrite par `hadron sheets`), une scène par fiche, la pièce équipée (corps,
--             pistolet, bombe, pod ou jambes), un film type par famille (sweep_* plus bas)
--             → traces/sweep/<famille>_<fiche>.log. SWEEP_ONLY = { "gun;gun002", … } pour
--             n'en jouer que certaines (pilote). SWEEP_OUT = "shots/" écrit les films dans un
--             autre dossier de traces/ (défaut : "sweep/").
-- (Phase 9) SHOTS = true : une capture d'écran à chaque image du film (de l'armement à la
--   fin) → traces/shots/<scène>_<image>.png, image = emu.framecount() à la fin de l'image ;
--   comparées par `hadron-client --film … --shots … --against traces/shots/<scène>`.
-- (Phase 9, EXP-038) VERTICES = n : un relevé de la table des polygones et des sommets de
--   melonDS toutes les n images pendant que la scène filme (de l'armement à la fin, comme
--   SHOTS ; le premier à la fin de la première image filmée), par gpu3d_read.py en mode
--   « dump » (gpu3d.lua), émulateur à l'arrêt : rien du jeu n'est lu par un guet ni écrit.
--   Le relevé fait à la fin de l'image N décrit l'écran de l'image N + 1 (capture
--   traces/shots/<scène>_<N + 1>.png avec SHOTS). Sortie : traces/shots/<scène>_vertices.log,
--   champs séparés par « ; », chaque relevé étiqueté par N = emu.framecount() :
--     #;sommets;<scène>;n;image d'armement      en tête
--     #;relevé;N;N + 1                          début d'un relevé (N + 1 : l'écran décrit)
--     I;N;nos x,y,z (S + 0x70);ceux de l'adversaire (S₂ + 0x70);notre état S + 0x48;le sien
--     F;N;adresse GPU3D;gardée/cherchée;banc courant;polygones dessinés;polygones et sommets
--       du banc en cours (0;0 : la liste vient d'être échangée pendant l'image N) ;
--       FlushAttributes;DISP3DCNT;DISP3DCNT du dessin;viewport (6);PolygonMode
--     L;N;lampes (direction, couleur, réciproque spéculaire) × 4;matériau courant (diffuse,
--       ambiante, spéculaire, émission);table de brillance utilisée;table;POLYGON_ATTR en
--       attente;en cours;dernière couleur;dernière normale;matrice des directions (16)
--     Y;N;rang dans la liste dessinée;rang d'envoi;banc;POLYGON_ATTR;TEXIMAGE_PARAM;PLTT_BASE;
--       nb de sommets;translucide;face vue;type;tampon W;masque d'ombre;ombre
--     W;N;rang du polygone;n° du sommet;rang dans la table;x écran;y écran (0 en haut);Z final
--       (24 bits);W final;couleur 5 bits r,g,b;bits bas de Color (FFF sauf sommet coupé);
--       FinalColor r,g,b;s;t (12.4);coupé;position après la matrice de découpe x,y,z,w;
--       position fine x,y (4 bits de fraction)
--     #;erreur Python;N                         si le lecteur a échoué
--     #;fin;image                               fin du film
--   (lignes F, L, Y, W : celles de vertex_probe.lua, écrites par gpu3d_read.py.)
--   Palier 3 (raster_probe.lua) : VERTICES_AT = { N, … } au lieu de la période ;
--   VERTICES_MODE = "full" : en plus, avant Python, une ligne
--     B;N;VRAMCNT A à I lus par le bus de l'ARM9 (hex);DISP3DCNT;DISPCNT A;BG0CNT;BLDCNT;
--       BLDALPHA;MASTER_BRIGHT A
--   puis les lignes R et V de gpu3d_read.py (format en tête de sa fonction vram) et la
--   mémoire vidéo dans le dossier VERTICES_VRAM ; VERTICES_LOG, VERTICES_ERR : autres
--   chemins. SHOTS_AT = { image, … } : seulement ces captures. Captures et journal par défaut
--   dans traces/<SWEEP_OUT> (défaut "shots/").
--   Sortie et erreurs de Python : traces/shots/<scène>_vertices.err.
--   (EXP-046) VERTICES_VRAM_SCENE = true : mémoire vidéo dans VERTICES_VRAM/<scène>.
-- (Phase 9, EXP-038, palier 4) ARENAS = { "stage030", … } : en mode balayage, chaque fiche est
--   filmée dans chacune de ces arènes au lieu du garage (scène <famille>_<fiche>_<arène>) : la
--   fiche « stage018 » demandée par le garage (LoadPerformFile, catégorie 12) est réécrite au
--   vol (comme stage_world.lua) ; les Robos, dont l'adresse change avec l'arène, sont repérés
--   à leurs premiers UpdateRobo (le nôtre = le n° 0, l'adresse la plus basse ; l'adversaire
--   0x3ACC plus loin) ; A martelé (une image sur deux) jusqu'à notre caméra du combat (mode 4,
--   ou 6 dans une rue) pour sortir du dé, puis attente sans toucher du premier tour de la
--   phase 5 (l'adversaire sorti à son tour : avant, rien ne bouge dans l'arène et les tapis
--   sont arrêtés) ; les Robos ne sont pas reposés (ils restent là où le lancement ou les
--   repères les ont mis). Ligne de plus, du R au bout du film :
--     Ph;image;compteur de boucle [sp + 0x124];phase   début de chaque tour (0x020E6824)
-- Variable facultative : PICKUP_ONLY = "vue" (une seule scène), ou une liste { "mur", "reprise" }.
-- (EXP-046) PICKUP_SCENES (une fonction qui rend d'autres scènes) et PICKUP_DONE (appelée à la
--   fin) : voir plus bas, après les films types du balayage ; utilisées par effects_probe.lua.
-- (Phase 9, palier A du moteur 2D) Variable globale FILM_SCENE : le nom de la scène pendant
--   qu'elle filme (de l'armement à la fin, comme les captures), nil sinon ; lue par
--   probe2d.lua pour savoir quelle scène il relève.
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --fullscreen --lua=...\pickup_film.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT_DIR = "C:/hadron/traces/"
local BUS = "ARM9 System Bus"
local S = 0x021C0248
local S2 = 0x021C3D14
local GUN = S + 0xD08
local RAND = 0x020C85B0

-- (Phase 9) Les captures d'écran : à la fin de chaque image, tant qu'une scène filme.
-- SHOTS_AT = { image, … } (EXP-038, palier 3) : seulement ces captures.
local shot_prefix = nil
local function listed(list)
  if list == nil then return nil end
  local set = {}
  for _, n in ipairs(list) do set[n] = true end
  return set
end
local shots_at = listed(SHOTS_AT)
if SHOTS then
  event.onframeend(function()
    if shot_prefix and (shots_at == nil or shots_at[emu.framecount()]) then
      client.screenshot(shot_prefix .. emu.framecount() .. ".png")
    end
  end)
end

-- (Phase 9, EXP-038) Les sommets : à la fin d'une image sur VERTICES, tant qu'une scène
-- filme. Le journal est rouvert à chaque écriture : Python y ajoute ses lignes entre deux.
-- Palier 3 : VERTICES_AT = { N, … } (liste explicite d'images, au lieu de la période),
-- VERTICES_MODE = "full" (sommets, registres et mémoire vidéo, écrite dans le dossier
-- VERTICES_VRAM), VERTICES_LOG et VERTICES_ERR (autres chemins du journal et des erreurs).
local vert_log, vert_err, vert_from, vert_vram = nil, nil, nil, nil
local vert_at = listed(VERTICES_AT)
local function vert_write(...)
  local f = assert(io.open(vert_log, "a"))
  f:write(table.concat({ ... }, ";"), "\n")
  f:close()
end
if VERTICES or VERTICES_AT then
  dofile("C:/hadron/tools/bizhawk-lua/gpu3d.lua")
  local function where(s)
    return table.concat({ memory.read_s32_le(s + 0x70, BUS), memory.read_s32_le(s + 0x74, BUS),
      memory.read_s32_le(s + 0x78, BUS) }, ",")
  end
  -- (palier 3) Registres lus côté DS par le bus de l'ARM9, pour vérifier ceux que Python lit
  -- dans melonDS : VRAMCNT A à I (0x04000240..0x04000249, 0x04000247 = WRAMCNT sauté),
  -- DISP3DCNT (0x04000060), et pour le mélange 2D : DISPCNT A (0x04000000), BG0CNT
  -- (0x04000008), BLDCNT, BLDALPHA (0x04000050, 52), MASTER_BRIGHT A (0x0400006C).
  local function bus_registers(n)
    local ok, line = pcall(function()
      local cnt = {}
      for a = 0x04000240, 0x04000249 do
        if a ~= 0x04000247 then cnt[#cnt + 1] = string.format("%02X", memory.read_u8(a, BUS)) end
      end
      return { "B", n, table.concat(cnt, ","),
        string.format("%08X", memory.read_u32_le(0x04000060, BUS)),
        string.format("%08X", memory.read_u32_le(0x04000000, BUS)),
        string.format("%04X", memory.read_u16_le(0x04000008, BUS)),
        string.format("%04X", memory.read_u16_le(0x04000050, BUS)),
        string.format("%04X", memory.read_u16_le(0x04000052, BUS)),
        string.format("%04X", memory.read_u16_le(0x0400006C, BUS)) }
    end)
    if ok then vert_write(table.unpack(line)) else vert_write("B", n, "erreur", tostring(line)) end
  end
  local mode = VERTICES_MODE or "dump"
  event.onframeend(function()
    if vert_log == nil then return end
    local n = emu.framecount()
    if vert_at then
      if not vert_at[n] then return end
    elseif (n - vert_from - 1) % VERTICES ~= 0 then
      return
    end
    vert_write("#", "relevé", n, n + 1)
    vert_write("I", n, where(S), where(S2), memory.read_s32_le(S + 0x48, BUS),
      memory.read_s32_le(S2 + 0x48, BUS))
    if mode == "full" then bus_registers(n) end
    if not gpu3d_read(mode, vert_log, n, vert_err, mode == "full" and vert_vram or nil) then
      vert_write("#", "erreur Python", n)
    end
  end)
end

local function at(x, z) return { math.floor(x * 4096), 410, math.floor(z * 4096) } end

-- equip_gun(nom), pour les scènes qui ont un champ `gun` (EXP-026).
EQUIP_ONLY = true
dofile("C:/hadron/tools/bizhawk-lua/equip_gun.lua")
-- equip_bomb(nom), pour les scènes qui ont un champ `bomb` (EXP-028).
dofile("C:/hadron/tools/bizhawk-lua/equip_bomb.lua")
local BOMB = S + 0x2E2C
-- equip_pod(nom), pour les scènes qui ont un champ `pod` (EXP-030).
dofile("C:/hadron/tools/bizhawk-lua/equip_pod.lua")
local POD = S + 0x3428
local POD_WORDS = (0x39F0 - 0x3428) // 4
-- equip_body(nom), pour les scènes qui ont un champ `body` (EXP-031 ; EXP-025).
dofile("C:/hadron/tools/bizhawk-lua/equip_body.lua")
-- equip_leg(nom), pour les scènes qui ont un champ `leg` (EXP-037 ; EXP-027).
dofile("C:/hadron/tools/bizhawk-lua/equip_leg.lua")

-- (palier 4) Les Robos d'une autre arène : S, S2 et les objets qui en dépendent, reposés dès
-- qu'on connaît leur adresse (les fonctions déjà écrites voient les nouvelles valeurs).
local ROBO_GAP = 0x3ACC
local function set_robos(s)
  S, S2 = s, s + ROBO_GAP
  GUN, BOMB, POD = S + 0xD08, S + 0x2E2C, S + 0x3428
end
-- L'arène filmée (nil : le garage), et la recherche des Robos (première adresse vue).
local arena_target, seeking, first_robo = nil, false, nil
-- Un tour de la phase 5 (le combat, les deux Robos sortis) a commencé.
local fight_seen = false
-- (intermède, palier 4) L'en-tête de départ (start_header.lua) : les tours de la phase 5 vus
-- dans ce relevé, l'arène A d'ArenaAnimStep, et l'en-tête à écrire avant la 1re ligne C.
dofile("C:/hadron/tools/bizhawk-lua/start_header.lua")
local fight_turns, arena_addr, header_due = 0, nil, false
-- Le prochain appel de caméra est le premier du tour : notre caméra (0x020E8E64 l'appelle
-- avant celle de l'adversaire, EXP-037).
local first_camera = false

local log = nil
local armed = false
-- La manette de l'adversaire (EXP-026, relevé 5) : boutons tenus donnés par la scène
-- (`play(..., foe)`), et ceux de son pas précédent. Lignes k : appuyées;relâchées;tenues.
-- Sa croix se lit avec la 2ᵉ caméra, identique à la nôtre dans l'arène de test.
local foe_held, foe_prev = 0, 0
local FOE_UP, FOE_DOWN, FOE_LEFT, FOE_RIGHT = 0x40, 0x80, 0x20, 0x10
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function u32(addr) return memory.read_u32_le(addr, BUS) end
local function i32(addr) return s32(u32(addr)) end
local function s16(addr) return memory.read_s16_le(addr, BUS) end
local function vec(addr) return table.concat({ i32(addr), i32(addr + 4), i32(addr + 8) }, ";") end
local function words(addr)
  local out = {}
  for i = 0, 0x98 - 4, 4 do out[#out + 1] = i32(addr + i) end
  return table.concat(out, ";")
end
local function robo(addr)
  return table.concat({ i32(addr + 0x70), i32(addr + 0x74), i32(addr + 0x78), i32(addr + 0x324) }, ";")
end
local function append_words(out, addr, n)
  for k = 0, n - 1 do out[#out + 1] = i32(addr + 4 * k) end
end

-- Manette (comme les films).
local dest = nil
event.on_bus_exec(function() dest = reg(1) end, 0x02027F30, "PadIn")
event.on_bus_exec(function()
  if dest == nil then return end
  if armed then
    log:write("K;", emu.framecount(), ";", memory.read_u16_le(dest + 4, BUS), ";",
      memory.read_u32_le(dest + 8, BUS), "\n")
  end
  dest = nil
end, 0x02028068, "PadOut")

-- L'adversaire au format de react_probe.lua (ligne R).
local function foe_line(s)
  local out = { "R", emu.framecount(), 2 }
  for k = 0, 11 do out[#out + 1] = memory.read_u8(s + k, BUS) end
  for _, off in ipairs({ 0x18, 0x22, 0x24, 0x26, 0x28 }) do out[#out + 1] = s16(s + off) end
  out[#out + 1] = memory.read_u16_le(s + 0x2A, BUS)
  for _, off in ipairs({ 0x34, 0x48, 0x58, 0x5C, 0x60, 0x68 }) do out[#out + 1] = i32(s + off) end
  out[#out + 1] = vec(s + 0x70)
  out[#out + 1] = vec(s + 0x7C)
  out[#out + 1] = vec(s + 0x94)
  out[#out + 1] = vec(s + 0xAC)
  append_words(out, s + 0x104, 9)
  out[#out + 1] = memory.read_u16_le(s + 0x3430, BUS)
  out[#out + 1] = i32(s + 0x38)
  out[#out + 1] = vec(s + 0xB8)
  out[#out + 1] = vec(s + 0xA0)
  for _, off in ipairs({ 0x3C, 0x40, 0x44, 0x64, 0x324 }) do out[#out + 1] = i32(s + off) end
  out[#out + 1] = vec(s + 0xF4)
  out[#out + 1] = i32(s + 0x54)
  out[#out + 1] = memory.read_u16_le(s + 0x16, BUS)
  log:write(table.concat(out, ";"), "\n")
end

-- Les deux Robos à l'entrée d'UpdateRobo : l'IA de l'adversaire rendue muette (toujours),
-- puis X pour nous (format d'anim_film.lua) et R pour lui.
event.on_bus_exec(function()
  local s = reg(0)
  -- (palier 4) Les Robos d'une autre arène : le premier vu, puis l'autre décide qui est n° 0.
  if seeking then
    if first_robo == nil then
      first_robo = s
      set_robos(s)
    elseif s == first_robo - ROBO_GAP then
      set_robos(s)
      seeking = false
    elseif s == first_robo + ROBO_GAP then
      seeking = false
    end
  end
  if s == S2 then
    -- Sa manette : les boutons tenus que la scène lui donne (0 = IA muette), lus comme une
    -- vraie manette (appuyés = nouveaux depuis son pas précédent).
    local pressed = foe_held & ~foe_prev
    local released = foe_prev & ~foe_held
    memory.write_u16_le(S2 + 0x3ABC, pressed, BUS)
    memory.write_u16_le(S2 + 0x3ABE, released, BUS)
    memory.write_u16_le(S2 + 0x3AC0, foe_held, BUS)
    foe_prev = foe_held
    if armed then
      -- (EXP-031) Sa boîte aux lettres (objet + 0x70 = S₂ + 0x374), avant qu'il la lise :
      -- l'attaque chargée y dépose son coup sans AddHit.
      local mail = { "M", emu.framecount() }
      append_words(mail, S2 + 0x374, 12)
      log:write(table.concat(mail, ";"), "\n")
      foe_line(S2)
      log:write("k;", emu.framecount(), ";", pressed, ";", released, ";", foe_held, "\n")
    end
    return
  end
  if s ~= S or not armed then return end
  local rotation = {}
  append_words(rotation, S + 0x104, 9)
  log:write(table.concat({ "X", emu.framecount(), S, reg(3), vec(S + 0x70), vec(S + 0x7C),
    vec(S + 0x94), i32(S + 0x68), memory.read_u8(S + 1, BUS), i32(S + 0x48),
    memory.read_s16_le(S + 0x24, BUS), memory.read_s8(S + 4, BUS),
    memory.read_s16_le(S + 0x22, BUS), i32(S + 0x5C), vec(S + 0xF4),
    memory.read_s8(S + 0xA, BUS), memory.read_u8(S, BUS), table.concat(rotation, ";"),
    memory.read_s8(S + 3, BUS) }, ";"), "\n")
  -- (EXP-031) L'attaque chargée : phase S + 5, « déjà touché » S + 6, S + 9, pas d'arrêt
  -- S + 0x18, direction S + 0xC4, fiche de l'attaque [objet + 0x730] = [S + 0xA34].
  -- (EXP-032) La jauge de la Fusion pure et les multiplicateurs.
  local soul = { "V", emu.framecount() }
  append_words(soul, S + 0x2C8, 15)
  for k = 0, 4 do soul[#soul + 1] = memory.read_u16_le(S + 0xAA0 + 2 * k, BUS) end
  log:write(table.concat(soul, ";"), "\n")
  log:write(table.concat({ "G", emu.framecount(), memory.read_s8(S + 5, BUS),
    memory.read_s8(S + 6, BUS), memory.read_s8(S + 9, BUS), memory.read_u16_le(S + 0x18, BUS),
    vec(S + 0xC4), hex(u32(S + 0xA34)) }, ";"), "\n")
  -- (EXP-052) Les PV des deux Robos (S + 0x34) à l'entrée de notre UpdateRobo.
  log:write("Hp;", emu.framecount(), ";", i32(S + 0x34), ";", i32(S2 + 0x34), "\n")
end, 0x020F5050, "RoboIn")

-- Caméras (comme les films).
local current = nil
event.on_bus_exec(function()
  local ours = first_camera
  first_camera = false
  if not armed then return end
  -- (intermède, palier 4) Le début du premier pas du film : l'en-tête de départ d'abord. Il
  -- attend notre caméra : un film parti entre les deux appels d'un tour (stage011 : sa 1re
  -- ligne C est celle de l'adversaire) commence au tour suivant (hadron_difftest::our_camera).
  if header_due and ours then
    log:write(start_header(emu.framecount(), S, S2, arena_addr, fight_turns), "\n")
    header_due = false
  end
  local cam, mode, obj, a = reg(0), reg(1), reg(2), reg(3)
  local base = u32(obj)
  log:write(table.concat({ "C", emu.framecount(), cam, mode,
    memory.read_u16_le(base + 0x168, BUS), memory.read_u16_le(base + 0x16A, BUS),
    robo(a), robo(u32(reg(13))), words(cam) }, ";"), "\n")
  current = cam
end, 0x020E8FB4, "CameraIn")
event.on_bus_exec(function()
  if current == nil then return end
  log:write(table.concat({ "D", emu.framecount(), current, words(current) }, ";"), "\n")
  current = nil
end, 0x020E959C, "CameraOut")

-- Notre pistolet, à l'entrée et à la sortie d'UpdateGun (format de gun_trace.lua).
local start = nil
local function gun_line(tag)
  local out = { tag, emu.framecount(), i32(RAND) }
  append_words(out, GUN, 16)
  append_words(out, start, 3)
  append_words(out, u32(GUN + 0x2118) + 4, 3)
  append_words(out, u32(GUN + 0x2114) + 4, 3)
  for slot = 0, 9 do append_words(out, GUN + 0x134 + 0x330 * slot, 12) end
  log:write(table.concat(out, ";"), "\n")
end
local inside = false
event.on_bus_exec(function()
  if reg(0) ~= GUN or not armed then return end
  inside = true
  start = reg(1)
  gun_line("I")
end, 0x020FC664, "GunIn")
event.on_bus_exec(function()
  if not inside then return end
  inside = false
  gun_line("O")
end, 0x020FD9CC, "GunOut")
event.on_bus_exec(function()
  if not armed or reg(0) ~= GUN then return end
  log:write(table.concat({ "T", emu.framecount(), s32(reg(1)), s32(reg(2)), s32(reg(3)),
    hex(reg(14)) }, ";"), "\n")
end, 0x020FC0D4, "GunStart")

-- Notre bombe (EXP-028) : l'objet entier (0x5FC octets) à l'entrée et à la sortie
-- d'UpdateBomb (0x020EB25C ; retours de la boucle du combat).
--   J;image;mots de l'objet (383)   entrée      j;image;mots   sortie
local function bomb_line(tag)
  local out = { tag, emu.framecount() }
  append_words(out, BOMB, 0x5FC // 4)
  log:write(table.concat(out, ";"), "\n")
end
local in_bomb = false
event.on_bus_exec(function()
  if reg(0) ~= BOMB or not armed then return end
  in_bomb = true
  bomb_line("J")
end, 0x020EB25C, "BombIn")
-- 0x020E9834 : le retour dans la boucle de l'arène de test (même ordre : Robo, pistolet, bombe).
for _, back in ipairs({ 0x020E4908, 0x020E4ACC, 0x020E9834 }) do
  event.on_bus_exec(function()
    if not in_bomb then return end
    in_bomb = false
    bomb_line("j")
  end, back, "BombOut" .. hex(back))
end

-- Notre pod (EXP-030) : l'objet (de S + 0x3428 à S + 0x39F0, 370 mots) à l'entrée et à la
-- sortie d'UpdatePod (0x020F20A0 ; sortie guettée à l'adresse de retour).
--   U;image;mots de l'objet   entrée      u;image;mots   sortie
local function pod_line(tag)
  local out = { tag, emu.framecount() }
  append_words(out, POD, POD_WORDS)
  log:write(table.concat(out, ";"), "\n")
end
local in_pod = false
local pod_exits = {}
local function pod_out()
  if not in_pod then return end
  in_pod = false
  pod_line("u")
end
event.on_bus_exec(function()
  if reg(0) ~= POD or not armed then return end
  in_pod = true
  pod_line("U")
  local back = reg(14) & 0xFFFFFFFE
  if not pod_exits[back] then
    pod_exits[back] = true
    event.on_bus_exec(pod_out, back, "PodOut" .. hex(back))
  end
end, 0x020F20A0, "PodIn")

-- Entrée d'AddHit (0x020F13A4).
event.on_bus_exec(function()
  if not armed then return end
  local sp = reg(13)
  local out = { "H", emu.framecount(), hex(reg(14)), hex(reg(0)), s32(reg(1)) }
  append_words(out, sp, 3)
  append_words(out, reg(2), 3)
  append_words(out, reg(3), 8)
  log:write(table.concat(out, ";"), "\n")
end, 0x020F13A4, "AddHit")

-- Attente du combat : la caméra passe en mode 1 puis en mode 4 (comme les films).
local mode, seen_one = nil, false
event.on_bus_exec(function()
  mode = reg(1)
  if mode == 1 then seen_one = true end
end, 0x020E8E64, "Modes")

-- (palier 4) L'arène filmée : la fiche demandée par le garage est réécrite au vol (8 lettres,
-- comme stage_world.lua), et le début de chaque tour noté (compteur de boucle, phase).
local function read_name(addr)
  local chars = {}
  for i = 0, 15 do
    local c = memory.read_u8(addr + i, BUS)
    if c == 0 then break end
    chars[#chars + 1] = string.char(c)
  end
  return table.concat(chars)
end
event.on_bus_exec(function()
  if arena_target == nil or reg(0) ~= 12 then return end
  local at = reg(1)
  local name = read_name(at)
  if name == arena_target then return end
  for i = 0, #arena_target do
    local c = (i < #arena_target) and string.byte(arena_target, i + 1) or 0
    memory.write_u8(at + i, c, BUS)
  end
  log:write("#;arène;", emu.framecount(), ";", name, " -> ", arena_target, "\n")
end, 0x02096A20, "ArenaName")
event.on_bus_exec(function()
  first_camera = true
  if arena_target == nil or log == nil then return end
  local ok, line, phase = pcall(function()
    local phase = i32(reg(9))
    return table.concat({ "Ph", emu.framecount(), u32(reg(13) + 0x124), phase }, ";"), phase
  end)
  if ok then
    -- Compté seulement avec sa ligne : l'en-tête dit autant de tours que de lignes Ph.
    if phase == 5 then fight_seen, fight_turns = true, fight_turns + 1 end
    log:write(line, "\n")
  end
end, 0x020E6824, "Turn")
-- (intermède, palier 4) ArenaAnimStep (0x02026570, r0 = l'arène A, EXP-047) : appelé par
-- CombatMain juste après chaque CombatTick, donc une fois le dessin du tour envoyé. A sert à
-- l'en-tête ; pendant le film, la ligne Td;image dit à quelle image le processeur a fini
-- d'envoyer le dessin du tour. Ne suffit pas à désigner la capture qui le montre (H-061,
-- réfutée au pas 4 : l'échange des images suit la puce 3D, une image plus tard ou non).
event.on_bus_exec(function()
  arena_addr = reg(0)
  if armed then log:write("Td;", emu.framecount(), "\n") end
end, 0x02026570, "ArenaAnimStep")

-- Un placement, noté même avant le film : film_play.lua le refait à la même image.
local function place(s, who, p)
  for i, c in ipairs(p) do
    memory.write_s32_le(s + 0x70 + 4 * (i - 1), c, BUS)
  end
  log:write("P;", emu.framecount(), ";", who, ";", table.concat(p, ";"), "\n")
end

-- `foe` (facultatif) : les boutons que l'adversaire tient pendant ce mouvement.
local function play(name, keys, frames, foe)
  log:write("#;", name, ";", emu.framecount(), "\n")
  foe_held = foe or 0
  for _ = 1, frames do
    joypad.set(keys)
    -- Le stylet (EXP-032) : posé au milieu de l'écran du bas.
    if keys.Touch then joypad.setanalog({ ["Touch X"] = 128, ["Touch Y"] = 96 }) end
    emu.frameadvance()
  end
  foe_held = 0
end

-- Attend (sans toucher) que `ready()` soit vrai, au plus `limit` images.
local function wait_for(name, ready, limit)
  log:write("#;", name, ";", emu.framecount(), "\n")
  local n = 0
  while not ready() and n < limit do
    emu.frameadvance()
    n = n + 1
  end
end

local A, B = { A = true }, { B = true }
-- Pas en l'air (S + 1 ≠ 2 : au sol, il vaut 0 ou 1) et en reprise (reprise restante
-- S + 0x24 lancée). Premier essai : « S + 1 = 1 » exigé, jamais vu (au sol, 0 aussi).
local function in_landing_lag()
  return memory.read_u8(S + 1, BUS) ~= 2 and s16(S + 0x24) > 0
end
-- Un vrai saut (A tenu 12 images, comme airdash_trace.lua) ; avec `airdash`, A relâché 6
-- images puis appuyé en l'air : l'airdash.
local function jump(name, airdash)
  play(name, A, 12)
  if airdash then
    play(name .. " relâche", {}, 6)
    play(name .. " airdash", A, 2)
  end
end

-- Le script des scènes « pistolet » (EXP-026) : un tir au sol, puis un tir en l'air (bloc
-- « air » de la fiche), chacun suivi d'assez d'images pour que la balle finisse.
local function gun_shots()
  play("repos", {}, 10)
  play("B sol", B, 2)
  play("vol sol", {}, 160)
  play("saut", A, 2)
  play("montée", {}, 6)
  play("B en l'air", B, 2)
  play("vol en l'air", {}, 180)
end

local SCENES = {
  {
    name = "vue",
    ours = at(-20, -20),
    foe = at(15, 15),
    script = function()
      play("gauche", { Left = true }, 40)
      play("droite", { Right = true }, 80)
      play("gauche 2", { Left = true }, 80)
      play("haut", { Up = true }, 60)
      play("bas", { Down = true }, 90)
      play("repos", {}, 20)
    end,
  },
  {
    name = "reprise",
    ours = at(-40, 30),
    foe = at(-55, 5),
    script = function()
      -- 1. Saut, B dès la reprise.
      jump("saut", false)
      wait_for("attente reprise", in_landing_lag, 200)
      play("B reprise", B, 2)
      play("vol", {}, 120)
      -- 2. Saut, B au deuxième pas de la reprise.
      jump("saut 2", false)
      wait_for("attente reprise 2", in_landing_lag, 200)
      play("attente un pas", {}, 2)
      play("B reprise 2", B, 2)
      play("vol 2", {}, 120)
      -- 3. Airdash, B pendant sa reprise (supplément de 8), au premier puis au 4ᵉ pas.
      for _, wait in ipairs({ 0, 6 }) do
        jump("saut airdash reprise " .. wait, true)
        wait_for("attente reprise airdash " .. wait, in_landing_lag, 300)
        if wait > 0 then play("attente " .. wait, {}, wait) end
        play("B reprise airdash " .. wait, B, 2)
        play("vol reprise airdash " .. wait, {}, 150)
      end
      -- 4. B à plusieurs moments d'un airdash (0, 4, 10, 16 images après l'appui).
      for _, delay in ipairs({ 0, 4, 10, 16 }) do
        jump("saut airdash " .. delay, true)
        if delay > 0 then play("attente " .. delay, {}, delay) end
        play("B airdash " .. delay, B, 2)
        play("vol " .. delay, {}, 150)
      end
    end,
  },
  {
    name = "mur",
    -- Premier essai : l'adversaire en −70, traversé avant d'atteindre le mur (il n'a reculé
    -- qu'à −71,2 ; nous butons à −76,04). Il est maintenant posé contre le mur.
    ours = at(-62, 0),
    foe = at(-75, 0),
    script = function()
      play("pousse", { Left = true }, 50)
      play("collés", {}, 30)
      play("pousse 2", { Left = true }, 30)
      play("recule", { Right = true }, 30)
      play("repos", {}, 20)
    end,
  },
  -- Phase 8, sous-étape 2 (EXP-026) : scènes « pistolet », notre Robo armé d'un autre
  -- pistolet (champ `gun`, équipé par equip_gun.lua). Rangée z = 15 : ni caisse (z ≤ 7) ni
  -- muret (z ≥ 20) entre les deux Robos (plan stage018_HIT).
  -- GU_SNIPER (gun005) : une balle, phases de 5, 6, 46 pas (42 + 42 de long, puis 5,2 par
  -- pas). Une scène par distance (les films ne savent pas reposer un Robo en route, et la
  -- croix suit la caméra du garage, de biais : deux essais de marche ont dévié vers un muret).
  -- À 140, 60 et 30 de l'adversaire : la balle touche en phase 2, 1, puis 0.
  { name = "sniper", gun = "gun005", ours = at(-70, 15), foe = at(70, 15), script = gun_shots },
  { name = "sniper_mi", gun = "gun005", ours = at(10, 15), foe = at(70, 15), script = gun_shots },
  { name = "sniper_pres", gun = "gun005", ours = at(40, 15), foe = at(70, 15), script = gun_shots },
  -- GU_FLARECAN (gun055) : 2 salves de 5 balles en étoile (144° + 72° par balle), phases de
  -- 10 et 3 pas à 4 par pas, la 3ᵉ sautée : chaque balle finit seule après 13 pas (≈ 52). Loin
  -- (140), elles meurent en vol ou contre le mur derrière nous ; près (30), celle qui part
  -- droit devant touche.
  { name = "flarecan", gun = "gun055", ours = at(-70, 15), foe = at(70, 15), script = gun_shots },
  -- Phase 8, sous-étape 2 (revue, 2026-11-17) : la case de balle la plus vieille réutilisée.
  -- Premier essai, GU_3WAY (9 balles par tir) : 9 cases au plus, les balles du 1ᵉʳ tir
  -- touchent ou meurent avant le 2ᵉ (33 pas plus tard). GU_TRAP (gun023) : 3 balles par
  -- tir, quasi immobiles 75 pas (des mines), puis 73 pas à 4,4 : B martelé ~150 pas, le
  -- 4ᵉ tir trouve les 9 premières en vie, soit 12 balles pour 10 cases.
  {
    name = "vieille",
    gun = "gun023",
    ours = at(-70, 15),
    foe = at(70, 15),
    script = function()
      play("repos", {}, 10)
      for k = 1, 50 do
        play("B " .. k, B, 2)
        play("après B " .. k, {}, 4)
      end
      play("vols", {}, 300)
    end,
  },
  { name = "flarecan_pres", gun = "gun055", ours = at(40, 15), foe = at(70, 15), script = gun_shots },
  -- GU_DRAGON (gun009) : balle lente (3,3 par pas) à forte traînée (`stop_time` = 20 : la
  -- traînée touche en vol, et une balle arrêtée reste 22 pas). À 60 sur la rangée dégagée :
  -- elle touche puis reste ; de part et d'autre de la caisse : elle s'y arrête et y reste.
  { name = "dragon", gun = "gun009", ours = at(10, 15), foe = at(70, 15), script = gun_shots },
  { name = "dragon_caisse", gun = "gun009", ours = at(-40, 0), foe = at(40, 0), script = gun_shots },
  -- GU_V_LASER (gun017) : deux rayons en V (−14° et +14°), sans virage, 8,4 par pas, traînée
  -- longue (`stop_time` = 38 : morceaux de 10 positions ; arrêté, il reste 40 pas). Rangée
  -- z = −65 : rien entre les Robos, les rayons finissent contre des murs. À 30, les rayons
  -- passent à 7,5 de chaque côté de l'adversaire ; il tient ensuite Bas (vers +z, caméra de
  -- l'arène de test) et entre dans le rayon du haut : pendant son vol (laser_vol), ou une
  -- fois arrêté contre le mur (laser_arret).
  {
    name = "laser_vol",
    gun = "gun017",
    ours = at(-70, -65),
    foe = at(-40, -65),
    script = function()
      play("repos", {}, 10)
      play("B", B, 2)
      play("vol", {}, 12)
      play("adversaire bas", {}, 20, FOE_DOWN)
      play("après", {}, 150)
    end,
  },
  -- GU_STUN (gun006) : très courte portée (7,1 par pas, 3 pas), virage de 25° par pas,
  -- `homing_front_only` = 0. À 14 sur la rangée dégagée.
  { name = "stun", gun = "gun006", ours = at(-70, 15), foe = at(-56, 15), script = gun_shots },
  -- GU_ARC_LEFT (gun011), « vise derrière » (`homing_front_only` = 0) : la balle part à 30° sur
  -- le côté sans virer (7 pas, ≈ 31), pivote sur place (3 pas), puis fonce. À 20, elle a
  -- déjà dépassé l'adversaire à la fin de la phase 0 : il est derrière elle. Rangée z = −5 :
  -- l'arc (±15,5) ne touche ni muret (z ≤ −25 ; x ≥ −50 et z ≥ 20) ni caisse (x ≥ −7).
  { name = "arc_pres", gun = "gun011", ours = at(-70, -5), foe = at(-50, -5), script = gun_shots },
  -- GU_RAYDARK (gun061) : dispersion au hasard (amplitude 6 372 ≈ 35° au sol, 910 en l'air),
  -- 5 salves d'une balle, 5 pas de vol (≈ 32) ; `field_0a` = 0 en phase 0 (rôle inconnu). À
  -- 25 sur la rangée dégagée : des balles touchent, d'autres passent à côté.
  { name = "raydark", gun = "gun061", ours = at(-70, 15), foe = at(-45, 15), script = gun_shots },
  -- À 25, les 10 balles touchent dès leur 1ᵉʳ pas (nez 6,0 : seuil 9,7). À 45, elles font
  -- tout leur vol dévié et finissent seules.
  { name = "raydark_loin", gun = "gun061", ours = at(-70, 15), foe = at(-25, 15), script = gun_shots },
  -- GU_FREEDA (gun036) : au sol, 2 balles par salve en éventail autour de l'horizontale
  -- (`fan_around_up` = 0, ±10°) ; en l'air, visée à plat (`keep_height` = 0), dispersion, puis
  -- en phase 1 la balle s'immobilise (vitesse 0) et se tourne vers notre Robo (`track_self`),
  -- avant de repartir en phase 2. À 40 sur la rangée dégagée. Premier essai en (−70, 15) :
  -- les balles du tir en l'air partent vers l'arrière (éventail de 135° et 180°) et touchaient
  -- le mur derrière nous en phase 0 ; en (30, 15), il y a ≈ 30 de libre derrière nous.
  { name = "freeda", gun = "gun036", ours = at(30, 15), foe = at(70, 15), script = gun_shots },
  -- GU_FANG (gun031) : au sol, départ décalé de 60° vers le haut (`pitch_offset`), visée à
  -- plat, éventail de −130° au début de la phase 1 (`spread_range` = 1), 12 par pas ; en l'air,
  -- une balle presque immobile (0,02 par pas) qui vire de 25° par pas. À 50.
  { name = "fang", gun = "gun031", ours = at(-70, 15), foe = at(-20, 15), script = gun_shots },
  -- GU_SPIKE_R (gun056) : départ tourné de 55° sur le côté (`yaw_offset`, d'un côté au sol, de
  -- l'autre en l'air) et de 35° vers le haut, 8 balles par salve ; phase 1 : virage fort (3
  -- pas) ; dispersion au début de la phase 2 (`spread_range` = 2). À 40 sur la rangée dégagée
  -- (en phase 0, les balles s'écartent d'≈ 12 en z, loin des murets).
  { name = "spike", gun = "gun056", ours = at(-70, 15), foe = at(-30, 15), script = gun_shots },
  -- Premier essai à 30 (comme laser_vol) : la traînée du rayon a touché l'adversaire dès son
  -- passage (tête à 6,75 du centre : c'est la traînée en vol), il n'a jamais rejoint le rayon
  -- arrêté. À 50, le rayon du haut passe à ≈ 11 : il le rejoint après l'arrêt du rayon contre
  -- le muret (x = 25), pendant les 40 pas où il reste.
  {
    name = "laser_arret",
    gun = "gun017",
    ours = at(-70, -65),
    foe = at(-20, -65),
    script = function()
      play("repos", {}, 10)
      play("B", B, 2)
      play("vol", {}, 30)
      play("adversaire bas", {}, 40, FOE_DOWN)
      play("après", {}, 150)
    end,
  },
  -- Phase 8, sous-étape 2 (EXP-028, côté Robo, pas 1) : la visée de la bombe au sol.
  -- BM_STANDARD sur la rangée dégagée : R bref (délai, lancer), puis R tenu 40 images avec
  -- Haut (le curseur poussé sur le côté : le Robo pivote vers lui), relâché.
  {
    name = "bombe",
    bomb = "bomb001",
    ours = at(-70, 15),
    foe = at(-30, 15),
    script = function()
      play("repos", {}, 10)
      play("R bref", { R = true }, 2)
      play("vol", {}, 120)
      play("R tenu haut", { R = true, Up = true }, 40)
      play("relâché", {}, 150)
    end,
  },
  -- (EXP-028, côté Robo, pas 3) la visée de la bombe en l'air : un saut, R bref près du sommet ;
  -- puis un saut, R tenu 40 images avec Haut (le Robo atterrit en pleine visée), relâché.
  {
    name = "bombe_air",
    bomb = "bomb001",
    ours = at(-70, 15),
    foe = at(-30, 15),
    script = function()
      play("repos", {}, 10)
      play("saut", A, 12)
      play("montée", {}, 4)
      play("R bref", { R = true }, 2)
      play("vol", {}, 150)
      play("saut 2", A, 12)
      play("R tenu haut", { R = true, Up = true }, 40)
      play("relâché", {}, 150)
    end,
  },
  -- Phase 8, sous-étape 2 (EXP-030, côté Robo) : le pod. PO_STANDARD sur la rangée dégagée :
  -- L à l'arrêt ; deux L de plus (le 3ᵉ trouve deux pods en vol : refusé par le Robo) ; marche
  -- vers le haut, puis L en marchant (le Robo glisse-t-il pendant son geste ?) ; L avec Gauche
  -- (le pod part selon la croix).
  {
    name = "pod",
    pod = "pod001",
    ours = at(-70, 15),
    foe = at(-30, 15),
    script = function()
      play("repos", {}, 10)
      play("L", { L = true }, 2)
      play("vol", {}, 12)
      play("L 2", { L = true }, 2)
      play("vol 2", {}, 12)
      play("L 3", { L = true }, 2)
      play("vols", {}, 200)
      play("marche haut", { Up = true }, 20)
      play("L en marchant", { Up = true, L = true }, 2)
      play("après", {}, 160)
      play("L gauche", { Left = true, L = true }, 2)
      play("après gauche", {}, 160)
    end,
  },
  -- (EXP-030) le pod en l'air : un grand saut (A tenu 20 images), L.
  {
    name = "pod_air",
    pod = "pod001",
    ours = at(-70, 15),
    foe = at(-30, 15),
    script = function()
      play("repos", {}, 10)
      play("saut", A, 20)
      play("L en l'air", { L = true }, 2)
      play("après", {}, 200)
    end,
  },
  -- (EXP-030) le pod à charge : PO_CHARGE (pod054, 30 pas) : L tenu 40 images (pleine), puis
  -- L tenu 10 images (partielle).
  {
    name = "pod_charge",
    pod = "pod054",
    ours = at(-70, 15),
    foe = at(-30, 15),
    script = function()
      play("repos", {}, 10)
      play("L tenu", { L = true }, 40)
      play("après", {}, 200)
      play("L tenu court", { L = true }, 10)
      play("après court", {}, 200)
    end,
  },
  -- Phase 8, sous-étape 3 (EXP-031, relevé 2) : l'attaque chargée de SP_07 (X). À portée :
  -- touche en phase 1, coup de genre 5 dans la boîte aux lettres (lignes M), DOWN.
  {
    name = "charge",
    ours = at(-70, 15),
    foe = at(-30, 15),
    script = function()
      play("repos", {}, 10)
      play("X", { X = true }, 2)
      play("après", {}, 260)
    end,
  },
  -- (EXP-031) Hors de portée (80) : les trois phases entières, sans touche.
  {
    name = "charge_loin",
    ours = at(-70, 15),
    foe = at(10, 15),
    script = function()
      play("repos", {}, 10)
      play("X", { X = true }, 2)
      play("après", {}, 80)
    end,
  },
  -- (EXP-031) L'adversaire marche (Haut sur sa croix, 0x40) pendant notre attaque : la
  -- direction le suit-elle, d'au plus body + 0x27E par pas ?
  {
    name = "charge_cote",
    ours = at(-70, 15),
    foe = at(-25, 15),
    script = function()
      play("repos", {}, 10)
      play("X", { X = true }, 2, 0x40)
      play("après", {}, 60, 0x40)
      play("fin", {}, 200)
    end,
  },
  -- (EXP-031) X en plein saut (A tenu 12 images) : l'attaque part-elle en l'air ?
  {
    name = "charge_air",
    ours = at(-70, 15),
    foe = at(-30, 15),
    script = function()
      play("repos", {}, 10)
      play("saut", A, 12)
      play("X en l'air", { X = true }, 2)
      play("après", {}, 260)
    end,
  },
  -- (EXP-031, relevé 3) L'attaque chargée d'autres corps (equip_body.lua) : X à 40 de
  -- l'adversaire, puis 260 images. Chaque corps ouvre un chemin que SP_07 ne prend pas.
  -- SF_01 : drapeaux 6 (bits 1 et 2), 0x272 = 2.
  {
    name = "charge_sf01",
    body = "SF_01",
    ours = at(-70, 15),
    foe = at(-30, 15),
    script = function()
      play("repos", {}, 10)
      play("X", { X = true }, 2)
      play("après", {}, 260)
    end,
  },
  -- WS_03 : drapeaux 7, 0x272 = 1, élan vers le haut, ruée à −120°.
  {
    name = "charge_ws03",
    body = "WS_03",
    ours = at(-70, 15),
    foe = at(-30, 15),
    script = function()
      play("repos", {}, 10)
      play("X", { X = true }, 2)
      play("après", {}, 260)
    end,
  },
  -- UG_04 : drapeaux 4, 0x272 = 4, virage nul, fin rapide, projection −90°.
  {
    name = "charge_ug04",
    body = "UG_04",
    ours = at(-70, 15),
    foe = at(-30, 15),
    script = function()
      play("repos", {}, 10)
      play("X", { X = true }, 2)
      play("après", {}, 260)
    end,
  },
  -- LT_01 : angles 70° et 90° : l'attaque décolle.
  {
    name = "charge_lt01",
    body = "LT_01",
    ours = at(-70, 15),
    foe = at(-30, 15),
    script = function()
      play("repos", {}, 10)
      play("X", { X = true }, 2)
      play("après", {}, 260)
    end,
  },
  -- FO_01 : élan vers l'arrière (179°), ruée à 13,8.
  {
    name = "charge_fo01",
    body = "FO_01",
    ours = at(-70, 15),
    foe = at(-30, 15),
    script = function()
      play("repos", {}, 10)
      play("X", { X = true }, 2)
      play("après", {}, 260)
    end,
  },
  -- LR_01 : boule énorme et décalée, vitesses nulles, échelle 1,5.
  {
    name = "charge_lr01",
    body = "LR_01",
    ours = at(-70, 15),
    foe = at(-30, 15),
    script = function()
      play("repos", {}, 10)
      play("X", { X = true }, 2)
      play("après", {}, 260)
    end,
  },
  -- MG_02 : phase 0 de 0 pas.
  {
    name = "charge_mg02",
    body = "MG_02",
    ours = at(-70, 15),
    foe = at(-30, 15),
    script = function()
      play("repos", {}, 10)
      play("X", { X = true }, 2)
      play("après", {}, 260)
    end,
  },
  -- SV_02 : drapeaux 0.
  {
    name = "charge_sv02",
    body = "SV_02",
    ours = at(-70, 15),
    foe = at(-30, 15),
    script = function()
      play("repos", {}, 10)
      play("X", { X = true }, 2)
      play("après", {}, 260)
    end,
  },
  -- SP_01 : virage de 50° par pas, élan à 14.
  {
    name = "charge_sp01",
    body = "SP_01",
    ours = at(-70, 15),
    foe = at(-30, 15),
    script = function()
      play("repos", {}, 10)
      play("X", { X = true }, 2)
      play("après", {}, 260)
    end,
  },
  -- AB_02 : projection vers le bas, trois phases inclinées.
  {
    name = "charge_ab02",
    body = "AB_02",
    ours = at(-70, 15),
    foe = at(-30, 15),
    script = function()
      play("repos", {}, 10)
      play("X", { X = true }, 2)
      play("après", {}, 260)
    end,
  },
  -- Bilan de la Phase 9, point 3 (EXP-057) : le double saut d'un corps de type 1 (AB_02),
  -- dont le son (case 10 du pupitre) n'avait jamais été relevé : sur place, puis en avançant.
  {
    name = "double_saut",
    body = "AB_02",
    ours = at(-70, 15),
    foe = at(40, 15),
    script = function()
      play("repos", {}, 10)
      jump("saut 1", true)
      play("retombée 1", {}, 90)
      play("saut 2", { Right = true, A = true }, 12)
      play("saut 2 relâche", { Right = true }, 6)
      play("saut 2 double", { Right = true, A = true }, 2)
      play("retombée 2", { Right = true }, 30)
      play("repos 2", {}, 60)
    end,
  },
  -- Phase 8, sous-étape 4 (EXP-032, relevé 6) : la Fusion pure, au sol. Le stylet posé ;
  -- la scène (54 tours sans pas) ; trois tirs pendant la fusion (47 PV) ; marche et saut ;
  -- puis on attend la fin de la fusion (450 pas) et de l'après-fusion (180 pas, saleté coupée
  -- dans l'arène de test).
  {
    name = "fusion",
    soul = true,
    ours = at(-70, 15),
    foe = at(-30, 15),
    script = function()
      play("repos", {}, 10)
      play("toucher", { Touch = true }, 4)
      play("scène", {}, 130)
      for k = 1, 3 do
        play("B " .. k, B, 2)
        play("après B " .. k, {}, 40)
      end
      play("marche", { Right = true }, 30)
      play("saut", A, 12)
      play("après saut", {}, 40)
      wait_for("fin de la fusion", function()
        return memory.read_s32_le(S + 0x2D0, BUS) == 0
      end, 1200)
      play("après-fusion", {}, 400)
    end,
  },
  -- (EXP-032) En plein saut : le Robo figé en l'air pendant la scène, puis la fusion.
  {
    name = "fusion_air",
    soul = true,
    ours = at(-70, 15),
    foe = at(-30, 15),
    script = function()
      play("repos", {}, 10)
      play("saut", A, 12)
      play("montée", {}, 4)
      play("toucher", { Touch = true }, 4)
      play("scène et chute", {}, 200)
      play("B", B, 2)
      play("après B", {}, 60)
    end,
  },
  {
    name = "rear",
    ours = at(-40, 30),
    foe = at(-49, 30),
    script = function()
      play("select", { Select = true }, 2)
      play("fondu", {}, 40)
      play("saut", A, 2)
      play("montée", A, 20)
      play("descente", {}, 60)
      play("saut haut", A, 2)
      play("montée haut", A, 30)
      play("airdash", A, 2)
      play("après airdash", {}, 90)
      play("saut 3", A, 2)
      play("vers lui", { Left = true }, 30)
      play("repos", {}, 60)
    end,
  },
}

-- EXP-037 : le balayage. Un film type par famille, assez court, qui fait passer la pièce par
-- ses chemins : le corps par tout le parcours (marche, saut, airdash, tir, bombe, pod, attaque
-- chargée au sol puis en l'air), le pistolet par un tir au sol et un en l'air, la bombe par un
-- lancer bref, tenu, puis en l'air, le pod au sol puis en l'air, les jambes par la marche, les
-- sauts et un airdash.
local function sweep_body()
  play("repos", {}, 10)
  play("vers lui", { Right = true }, 15)
  play("retour", { Left = true }, 15)
  play("repos 2", {}, 10)
  jump("saut", false)
  play("chute", {}, 60)
  jump("saut airdash", true)
  play("chute airdash", {}, 90)
  play("B sol", B, 2)
  play("vol sol", {}, 100)
  play("saut tir", A, 12)
  play("B en l'air", B, 2)
  play("vol en l'air", {}, 120)
  play("R bref", { R = true }, 2)
  play("vol bombe", {}, 150)
  play("L", { L = true }, 2)
  play("vol pod", {}, 150)
  play("X", { X = true }, 2)
  play("après X", {}, 200)
  play("saut X", A, 12)
  play("X en l'air", { X = true }, 2)
  play("après X en l'air", {}, 260)
end

local function sweep_bomb()
  play("repos", {}, 10)
  play("R bref", { R = true }, 2)
  play("vol", {}, 150)
  play("R tenu haut", { R = true, Up = true }, 40)
  play("relâché", {}, 150)
  play("saut", A, 12)
  play("montée", {}, 4)
  play("R en l'air", { R = true }, 2)
  play("vol en l'air", {}, 150)
end

local function sweep_pod()
  play("repos", {}, 10)
  play("L", { L = true }, 2)
  play("vol", {}, 200)
  play("saut", A, 20)
  play("L en l'air", { L = true }, 2)
  play("après", {}, 200)
end

local function sweep_leg()
  play("repos", {}, 10)
  play("vers la droite", { Right = true }, 30)
  play("vers la gauche", { Left = true }, 30)
  jump("saut", false)
  play("chute", {}, 60)
  jump("saut airdash", true)
  play("chute airdash", {}, 90)
  play("saut long", A, 30)
  play("chute longue", {}, 90)
end

-- Par famille : le film type, et les places des deux Robos (rangée z = 15, dégagée). Le
-- pistolet tire à 60 de l'adversaire (assez près pour toucher, assez loin pour les balles
-- lentes) ; les jambes courent loin de lui.
local SWEEP = {
  body = { script = sweep_body, ours = at(-70, 15), foe = at(-30, 15) },
  gun = { script = gun_shots, ours = at(-10, 15), foe = at(50, 15) },
  bomb = { script = sweep_bomb, ours = at(-70, 15), foe = at(-30, 15) },
  pod = { script = sweep_pod, ours = at(-70, 15), foe = at(-30, 15) },
  leg = { script = sweep_leg, ours = at(-70, 15), foe = at(70, 15) },
}

-- (EXP-046) PICKUP_SCENES = function(outils) … end : des scènes écrites par un autre script
-- (effects_probe.lua), qui remplacent la liste SCENES. `outils` donne ce qu'il faut pour les
-- écrire : play, jump, wait_for, at, gun_shots, les films types du balayage (sweep = SWEEP),
-- les scènes de la liste ci-dessus (scenes, à reprendre par leur nom), A, B et les boutons de
-- l'adversaire (FOE_*, dont FOE_B = 0x2, le bit de B). Le champ `out` d'une scène choisit son
-- film (chemin sous traces/). Sans effet quand SWEEP_LIST est posé (le balayage remplace la
-- liste ensuite). PICKUP_ONLY choisit toujours parmi les scènes rendues.
if PICKUP_SCENES then
  SCENES = PICKUP_SCENES({
    play = play, jump = jump, wait_for = wait_for, at = at, gun_shots = gun_shots,
    sweep = SWEEP, scenes = SCENES, A = A, B = B,
    FOE_UP = FOE_UP, FOE_DOWN = FOE_DOWN, FOE_LEFT = FOE_LEFT, FOE_RIGHT = FOE_RIGHT, FOE_B = 0x2,
  })
end

if SWEEP_LIST then
  local only = nil
  if SWEEP_ONLY then
    only = {}
    for _, key in ipairs(SWEEP_ONLY) do only[key] = true end
  end
  SCENES = {}
  for line in io.lines(SWEEP_LIST) do
    local family, sheet = line:match("^(%w+);([%w_]+)")
    if family and SWEEP[family] and (only == nil or only[family .. ";" .. sheet]) then
      local kind = SWEEP[family]
      -- (palier 4) Une scène par arène de ARENAS (nil : le garage seul, Robos reposés).
      for _, arena in ipairs(ARENAS or { false }) do
        local name = family .. "_" .. sheet .. (arena and ("_" .. arena) or "")
        local scene = {
          name = name,
          out = (SWEEP_OUT or "sweep/") .. name .. ".log",
          ours = (not arena) and kind.ours or nil,
          foe = (not arena) and kind.foe or nil,
          script = kind.script,
          arena = arena or nil,
        }
        -- Le champ qui équipe la pièce : scene.body, scene.gun, scene.bomb, scene.pod, scene.leg.
        scene[family] = sheet
        SCENES[#SCENES + 1] = scene
      end
    end
  end
end

local function wanted(name)
  if PICKUP_ONLY == nil then return true end
  if type(PICKUP_ONLY) == "table" then
    for _, only in ipairs(PICKUP_ONLY) do
      if only == name then return true end
    end
    return false
  end
  return PICKUP_ONLY == name
end

for _, scene in ipairs(SCENES) do
  if wanted(scene.name) then
    log = assert(io.open(OUT_DIR .. (scene.out or ("pickup_" .. scene.name .. ".log")), "w"))
    armed = false
    fight_turns, header_due = 0, false
    mode, seen_one = nil, false
    foe_held, foe_prev = 0, 0
    log:write("#;IA muette;", emu.framecount(), "\n")
    -- (palier 4) Le garage reprend ses Robos ; une autre arène les cherche.
    set_robos(0x021C0248)
    arena_target, seeking, first_robo = scene.arena, scene.arena ~= nil, nil
    fight_seen = false
    assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
    if scene.body then equip_body(scene.body) end
    if scene.gun then equip_gun(scene.gun) end
    if scene.bomb then equip_bomb(scene.bomb) end
    if scene.pod then equip_pod(scene.pod) end
    if scene.leg then equip_leg(scene.leg) end
    joypad.set({ R = true })
    emu.frameadvance()
    joypad.set({ R = true })
    emu.frameadvance()
    local waited = 0
    -- (palier 4) Dans une autre arène : jusqu'à la caméra du combat (4, ou 6 dans une rue),
    -- lancement depuis le cube compris (A martelé, une image sur deux, pour sortir du dé),
    -- puis, sans toucher, jusqu'au combat (phase 5 : l'adversaire aussi est sorti).
    local limit = scene.arena and 3000 or 900
    while not (seen_one and (mode == 4 or (scene.arena and mode == 6))) and waited < limit do
      if scene.arena and waited % 2 == 0 then joypad.set(A) end
      emu.frameadvance()
      waited = waited + 1
    end
    while scene.arena and not fight_seen and waited < limit do
      emu.frameadvance()
      waited = waited + 1
    end
    if scene.arena then
      log:write("#;combat;", emu.framecount(), ";attente;", waited, ";robos;", hex(S), ";",
        hex(S2), "\n")
    end
    for _ = 1, 30 do emu.frameadvance() end
    if scene.ours then place(S, 1, scene.ours) end
    if scene.foe then place(S2, 2, scene.foe) end
    for _ = 1, 30 do emu.frameadvance() end
    -- (EXP-047, palier 3) ARENA_PLACE = { stage014 = { x, y, z } } : notre Robo posé là (fx32)
    -- juste avant le film (sur un bloc msh_push : le bloc part au premier pas du film).
    if scene.arena and ARENA_PLACE and ARENA_PLACE[scene.arena] then
      place(S, 1, ARENA_PLACE[scene.arena])
    end
    -- (EXP-032) La jauge forcée : autorisée et pleine (le maximum lu, 450).
    if scene.soul then
      memory.write_s32_le(S + 0x2C8 + 0x20, 1, BUS)
      memory.write_s32_le(S + 0x2C8 + 0xC, memory.read_s32_le(S + 0x2C8 + 0x14, BUS), BUS)
    end
    log:write("#;ordre;", memory.read_u16_le(S + 0x1A, BUS), ";",
      memory.read_u16_le(S2 + 0x1A, BUS), "\n")
    -- (intermède, palier 4) La poussée du sol et les réacteurs de nos deux Robos (autrefois
    -- lignes #;poussée et #;réacteurs, notées ici, à une frontière d'image) vont dans l'en-tête
    -- de départ, écrit au début du premier pas du film (sonde CameraIn).
    header_due = true
    armed = true
    -- (palier 3) Captures et sommets dans le dossier du film (SWEEP_OUT, défaut "shots/").
    local shots_dir = OUT_DIR .. (SWEEP_OUT or "shots/")
    if SHOTS then shot_prefix = shots_dir .. scene.name .. "_" end
    FILM_SCENE = scene.name
    if VERTICES or VERTICES_AT then
      vert_log = VERTICES_LOG or (shots_dir .. scene.name .. "_vertices.log")
      vert_err = VERTICES_ERR or (shots_dir .. scene.name .. "_vertices.err")
      vert_from = emu.framecount()
      -- (EXP-046) VERTICES_VRAM_SCENE = true : la mémoire vidéo de chaque scène dans son
      -- propre sous-dossier (VERTICES_VRAM/<scène>), pour que plusieurs scènes relevées aux
      -- mêmes images ne s'écrasent pas (Python crée le dossier).
      vert_vram = VERTICES_VRAM
      if VERTICES_VRAM and VERTICES_VRAM_SCENE then vert_vram = VERTICES_VRAM .. "/" .. scene.name end
      local f = assert(io.open(vert_log, "w")); f:close()
      f = assert(io.open(vert_err, "w")); f:close()
      vert_write("#", "sommets", scene.name,
        VERTICES_AT and table.concat(VERTICES_AT, ",") or VERTICES, vert_from)
    end
    -- (EXP-037) L'image de l'objet d'animation de chaque état (0 à 37) au départ du film :
    -- [[S + 0x1C8 + 4 × état]], « - » si l'objet n'est pas en RAM. Un dessin figé repose
    -- l'image de l'objet de l'état courant, héritée d'avant le film.
    local frames = { "A", emu.framecount() }
    for k = 0, 37 do
      local obj = memory.read_u32_le(S + 0x1C8 + 4 * k, BUS)
      if obj >= 0x02000000 and obj < 0x02400000 then
        frames[#frames + 1] = s32(memory.read_u32_le(obj, BUS))
      else
        frames[#frames + 1] = "-"
      end
    end
    log:write(table.concat(frames, ";"), "\n")
    log:write("#;début;", emu.framecount(), "\n")
    scene.script()
    log:write("#;fin;", emu.framecount(), "\n")
    armed = false
    arena_target, seeking = nil, false
    shot_prefix = nil
    FILM_SCENE = nil
    if vert_log then
      vert_write("#", "fin", emu.framecount())
      vert_log = nil
    end
    log:close()
  end
end
-- (EXP-046) PICKUP_DONE = function() … end : appelée une fois toutes les scènes jouées, juste
-- avant la fermeture (effects_probe.lua y ferme son journal).
if PICKUP_DONE then PICKUP_DONE() end
-- (gpu3d.lua, mode serveur) Le lecteur Python caché s'arrête avec le relevé.
if gpu3d_stop then gpu3d_stop() end
client.exit()
