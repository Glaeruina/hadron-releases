-- Phase 9, sous-étape 5, EXP-046 : la liste des effets des deux Robos, pas à pas. ROM USA.
-- Lancé par l'assistant (une instance, ou plusieurs par parallel.py, voir plus bas).
--
-- Image : chaque Robo porte une boîte à confettis (docs/re/systems/effects.md) : une liste
-- chaînée de 15 nœuds en E + 0x340 (réserve en E + 0x344), plus la case KABE_HIT à part en
-- E + 0x30C, avec E = S + 0x3A4. On rejoue des films de pickup_film.lua (scènes déjà écrites,
-- ou nouvelles, données par PICKUP_SCENES) et on photographie la boîte des deux Robos à chaque
-- pas, en lecture seule (aucune écriture en mémoire de plus que les films eux-mêmes, aucun
-- appel externe, aucun guet de lecture ou d'écriture : quatre guets d'exécution).
--
-- Moments (code lu, effects.md §1) : UpdateRobo appelle UpdateRoboEffects (0x020F0964) en
-- 0x020F9C7C, puis DrawRoboEffects (0x020F07DC) en 0x020F9C84 ; les effets nés dans UpdateGun
-- (salve, balle) arrivent après, dans le même pas.
--
-- Sortie (dossier traces/probe/effects/, à créer avant : Lua ne crée pas de dossier) :
--   <scène>.log           le film (format de pickup_film.lua ; gun_gun001 et gun_gun017 :
--                         identiques à traces/sweep/gun_<fiche>.log)
--   <scène>_effects.log   les effets, champs séparés par « ; », image = emu.framecount() :
--     #;effets;<scène>;image                      en tête (premier guet de la scène)
--     #;combat;image;[sp];[sp + 4];[[sp + 4] + 0x3C]
--                         à la première entrée d'UpdateRobo (0x020F5050) de notre Robo :
--                         5ᵉ et 6ᵉ arguments (hex), puis le « mode » [combat + 0x3C] lu par
--                         l'appel 7 (attaque chargée) ; « - » si [sp + 4] n'est pas en RAM
--     e;image;robo;tête;n;réserve;m;nœud × n;KABE_HIT
--                         à l'entrée d'UpdateRoboEffects : la boîte AVANT la mise à jour du pas
--                         (effets nés au pas précédent après la mise à jour, et ceux nés plus
--                         tôt dans cet UpdateRobo)
--     E;image;robo;tête;n;réserve;m;nœud × n;KABE_HIT
--                         à l'entrée de DrawRoboEffects appelée par UpdateRobo (retour
--                         0x020F9C88) : la boîte APRÈS la mise à jour, celle qui est dessinée
--     Ex;image;robo;adresse de retour;…           la même chose pour un autre appelant de
--                         DrawRoboEffects (dessin sans mise à jour, tours impairs du KO)
--     N;image;robo;appel;genre;argument;place x,y,z;direction x,y,z;réserve;durée KABE_HIT
--                         à l'entrée de RoboEffectSpawn (0x020F0B10) : appel = adresse de
--                         l'instruction d'appel (retour − 4 : le n° d'appel se lit dans le
--                         tableau §2 d'effects.md, ci-dessous), genre (5ᵉ argument, [sp]),
--                         argument (r3, signé), place [r1] et direction [r2] (« - » si nul),
--                         réserve et durée de la case KABE_HIT à ce moment (avant la naissance)
--   avec
--     robo        1 = notre Robo (E = 0x021C05EC), 2 = l'adversaire (0x021C40B8), sinon E en hex
--     tête, réserve  rang du premier nœud (0 à 14 : nœud = E + 0x34 × rang), « - » si vide
--     n, m        nombre de nœuds dans la liste, dans la réserve (n + m = 15 attendu)
--     nœud        rang,genre,durée,image,échelle,x,y,z, de la tête à la queue (du plus récent
--                 au plus ancien) : genre +0x0C (s32), durée +0x08 (s16), image +0x10,
--                 échelle +0x14, place +0x18 (fx32 signés) ; « ,!prev=<hex> » ajouté si le
--                 lien arrière +0x00 n'est pas le nœud précédent (0 pour la tête)
--     KABE_HIT    durée,image,échelle,x,y,z,dx,dy,dz (E + 0x314, 0x31C, 0x320, 0x324, 0x334),
--                 toujours le DERNIER champ de la ligne
--   Erreurs : un pointeur de nœud (tête, réserve ou lien +0x04) hors de E .. E + 15 × 0x34,
--   ou pas sur un début de nœud, donne un champ « !<hex> » à sa place et arrête le parcours
--   (m vaut alors « ! » pour la réserve) ; plus de 15 nœuds : champ « !boucle ».
--
-- Appels de RoboEffectSpawn (effects.md §2) : 0x020F7A94 (7, HIDAN de l'attaque chargée, dans
-- la boîte de l'adversaire), 0x020F7AC8 (8, GUN_KABE_HIT de la ruée), 0x020F9124 (10,
-- KABE_HIT), 0x020FC098 (11, OVER_LOAD), 0x020FCA24 (12, GUN_KABE_HIT canon dans le décor),
-- 0x020FCAEC (13, GUN_FIRE), 0x020FD024 (14, GUN_KABE_HIT balle arrêtée par le décor),
-- 0x020FD414 (15, HIDAN balle en vol), 0x020FD950 (16, HIDAN traînée d'une balle arrêtée),
-- 0x02101A1C (17, SB_OFF) ; 0x020F2FFC … 0x020F3A20 (1 à 6) = Robo distant, jamais attendus.
--
-- Scènes (toutes dans l'arène de test stage018, IA de l'adversaire muette ; les mouvements et
-- leurs images sont dans le film, lignes « #;<mouvement>;image ») :
--   gun_gun001    film « pistolet » du balayage, GU_BASIC à 60 : GUN_FIRE (13) à chaque
--                 salve (3 par tir), HIDAN (15) à chaque touche, au sol (B vers 4443) puis en
--                 l'air (B vers 4613)
--   gun_gun017    même film, GU_V_LASER : GUN_FIRE ; les rayons passent à côté (±14°) et
--                 finissent contre les murs : GUN_KABE_HIT (14)
--   laser_vol     (pickup_film) GU_V_LASER, l'adversaire entre dans le rayon en vol : HIDAN (15)
--   laser_arret   (pickup_film) il rejoint le rayon arrêté contre le muret : GUN_KABE_HIT (14)
--                 puis HIDAN (16) au centre de l'adversaire
--   dragon_caisse (pickup_film) GU_DRAGON contre la caisse : GUN_KABE_HIT (14) ; la 2ᵉ balle
--                 détruit la caisse (H-038)
--   canon_caisse  (nouvelle) GU_BASIC, notre Robo collé à la caisse (x = −11,3, z = 0),
--                 l'adversaire derrière elle : canon dans la caisse → GUN_KABE_HIT (12) pour
--                 chaque balle, puis GUN_FIRE (13) [HYPOTHÈSE : le bout du canon dépasse le bord
--                 de la caisse ; sinon les balles s'y arrêtent en vol, appel 14] ; deux tirs au
--                 sol, un en l'air (3 balles chacun ; caisse à 210 PV, 26 par balle : si toutes
--                 la touchent, elle casse à la 9ᵉ, la dernière du tir en l'air [HYPOTHÈSE])
--   charge        (pickup_film) X à 40 : ruée, GUN_KABE_HIT (8) aux pas impairs dans NOTRE boîte,
--                 HIDAN (7) dans celle de l'ADVERSAIRE à la touche (si [combat + 0x3C] ≠ 0)
--   charge_loin   (pickup_film) X à 80, sans touche : GUN_KABE_HIT (8) sur toute la phase 1
--   kabe          (nouvelle) notre Robo saute contre le mur gauche (contour msh_area, x = −80,
--                 bloqué à −75,975, EXP-018 relevé 4 « saut contre le mur ») : KABE_HIT (10),
--                 une seule à la fois (8 pas), dans la case à part ; trois approches : saut
--                 avec Gauche, airdash vers le mur, grand saut collé au mur
--   surcharge     (nouvelle) notre Robo armé de GU_TRAP (gun023 : mines quasi immobiles 75 pas,
--                 octet +0x0A = 1), B martelé ; l'adversaire (GU_DUMMY, gun999 : comme
--                 GU_BASIC, usure 280 par balle) tire 4 salves par sa manette (B = 0x2, lignes
--                 k du film) : notre usure dépasse 1 050 (fiche SP_07) au 4ᵉ ou 5ᵉ coup reçu
--                 → DOWN depuis debout → nos balles éteintes : OVER_LOAD (11) à la place de
--                 chacune, dans NOTRE boîte (avec 10 cases et des GUN_FIRE, la réserve de 15
--                 peut s'épuiser) [HYPOTHÈSE : premier film où l'adversaire tire par sa manette]
--   fusion        (pickup_film) Fusion pure jusqu'à sa fin : SB_OFF (17), 30 pas, recollé au
--                 centre du Robo (scène longue, ≈ 2 000 images)
-- PICKUP_ONLY = { "kabe", … } (posé avant ce fichier) : seulement ces scènes.
--
-- Pas par le serveur (server.lua) : PICKUP_SCENES et PICKUP_DONE, globales, y resteraient
-- posées pour les relevés suivants qui passent par pickup_film.lua.
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py), dossier à créer avant :
--   mkdir -p C:/hadron/traces/probe/effects
--   "C:/Emulators/BizHawk/EmuHawk.exe" --fullscreen "--lua=C:/hadron/tools/bizhawk-lua/effects_probe.lua" "C:/hadron/rom/cra-usa.nds"
-- En plusieurs instances (les scènes réparties, PICKUP_ONLY posé par chaque script d'instance) :
--   python -I tools/bizhawk-lua/parallel.py tools/bizhawk-lua/effects_probe.lua 3 --var PICKUP_ONLY gun_gun001 gun_gun017 laser_vol laser_arret dragon_caisse canon_caisse charge charge_loin kabe surcharge fusion

local BUS = "ARM9 System Bus"
local DIR = "C:/hadron/traces/probe/effects/"
local REL = "probe/effects/"
-- Les objets des effets des deux Robos du garage (S = 0x021C0248, S₂ = 0x021C3D14).
local OURS_E, FOE_E = 0x021C0248 + 0x3A4, 0x021C3D14 + 0x3A4
local OURS_S = 0x021C0248
local NODE, NODES = 0x34, 15
local KABE, HEAD, POOL = 0x30C, 0x340, 0x344

local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function signed(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function u32(addr) return memory.read_u32_le(addr, BUS) end
local function s32(addr) return signed(u32(addr)) end
local function s16(addr) return memory.read_s16_le(addr, BUS) end
local function vec(addr) return s32(addr) .. "," .. s32(addr + 4) .. "," .. s32(addr + 8) end

local function who(e)
  if e == OURS_E then return "1" end
  if e == FOE_E then return "2" end
  return hex(e)
end

-- Le rang d'un pointeur de nœud (0 à 14), « - » pour 0, nil s'il ne tombe pas sur un nœud.
local function rank(e, p)
  if p == 0 then return "-" end
  local d = p - e
  if d >= 0 and d < NODES * NODE and d % NODE == 0 then return d // NODE end
  return nil
end

-- Le journal de la scène qui filme (FILM_SCENE, posée par pickup_film.lua), ouvert à son
-- premier guet, fermé quand une autre scène commence ou à la fin (PICKUP_DONE).
local file, file_scene, combat_done = nil, nil, false
local function journal()
  local scene = FILM_SCENE
  if scene ~= file_scene then
    if file then file:close() end
    file, file_scene, combat_done = nil, scene, false
    if scene then
      file = assert(io.open(DIR .. scene .. "_effects.log", "w"))
      file:write("#;effets;", scene, ";", emu.framecount(), "\n")
    end
  end
  return file
end
local function write(fields) file:write(table.concat(fields, ";"), "\n") end

-- Une liste parcourue depuis `first` : les champs de ses nœuds (avec `fields`), leur nombre,
-- et une erreur éventuelle (le champ « ! » est déjà dans la liste rendue).
local function walk(e, first, fields)
  local out, n, prev, p = {}, 0, 0, first
  while p ~= 0 do
    local r = rank(e, p)
    if r == nil then
      out[#out + 1] = "!" .. hex(p)
      return out, n, true
    end
    if n >= NODES then
      out[#out + 1] = "!boucle"
      return out, n, true
    end
    n = n + 1
    if fields then
      local f = table.concat({ r, s32(p + 0x0C), s16(p + 0x08), s32(p + 0x10), s32(p + 0x14),
        vec(p + 0x18) }, ",")
      if u32(p) ~= prev then f = f .. ",!prev=" .. hex(u32(p)) end
      out[#out + 1] = f
    end
    prev = p
    p = u32(p + 4)
  end
  return out, n, false
end

-- La boîte d'un Robo : e / E / Ex (voir l'en-tête).
local function state(head_fields, e)
  local head, pool = u32(e + HEAD), u32(e + POOL)
  local nodes, n = walk(e, head, true)
  local _, m, bad = walk(e, pool, false)
  local line = head_fields
  line[#line + 1] = rank(e, head) or ("!" .. hex(head))
  line[#line + 1] = n
  line[#line + 1] = rank(e, pool) or ("!" .. hex(pool))
  line[#line + 1] = bad and "!" or m
  for _, f in ipairs(nodes) do line[#line + 1] = f end
  local k = e + KABE
  line[#line + 1] = table.concat({ s16(k + 0x08), s32(k + 0x10), s32(k + 0x14), vec(k + 0x18),
    vec(k + 0x28) }, ",")
  write(line)
end

-- Le mode du combat, une fois par scène, à l'entrée de notre UpdateRobo.
event.on_bus_exec(function()
  if reg(0) ~= OURS_S or not journal() or combat_done then return end
  combat_done = true
  local sp = reg(13)
  local fifth, combat = u32(sp), u32(sp + 4)
  local mode = "-"
  if combat >= 0x02000000 and combat < 0x02400000 then mode = s32(combat + 0x3C) end
  write({ "#", "combat", emu.framecount(), hex(fifth), hex(combat), mode })
end, 0x020F5050, "FxRoboIn")

-- Avant la mise à jour (entrée d'UpdateRoboEffects, r0 = E).
event.on_bus_exec(function()
  if not journal() then return end
  local e = reg(0)
  state({ "e", emu.framecount(), who(e) }, e)
end, 0x020F0964, "FxUpdate")

-- Après la mise à jour (entrée de DrawRoboEffects, r0 = E ; retour 0x020F9C88 dans UpdateRobo).
event.on_bus_exec(function()
  if not journal() then return end
  local e, back = reg(0), reg(14) & 0xFFFFFFFE
  if back == 0x020F9C88 then
    state({ "E", emu.framecount(), who(e) }, e)
  else
    state({ "Ex", emu.framecount(), who(e), hex(back) }, e)
  end
end, 0x020F07DC, "FxDraw")

-- Chaque naissance demandée (entrée de RoboEffectSpawn).
event.on_bus_exec(function()
  if not journal() then return end
  local e, place, dir, sp = reg(0), reg(1), reg(2), reg(13)
  local pool = u32(e + POOL)
  write({ "N", emu.framecount(), who(e), hex((reg(14) & 0xFFFFFFFE) - 4), s32(sp), signed(reg(3)),
    place ~= 0 and vec(place) or "-", dir ~= 0 and vec(dir) or "-",
    rank(e, pool) or ("!" .. hex(pool)), s16(e + KABE + 0x08) })
end, 0x020F0B10, "FxSpawn")

-- Le journal de la dernière scène, vidé à chaque fin d'image et fermé à la fin.
event.onframeend(function()
  if file then file:flush() end
  if FILM_SCENE == nil and file then journal() end
end)
PICKUP_DONE = function()
  if file then file:close() end
  file, file_scene = nil, nil
end

-- Les scènes (voir l'en-tête), rendues à pickup_film.lua.
PICKUP_SCENES = function(t)
  local play, at, A, B = t.play, t.at, t.A, t.B
  local function out(name) return REL .. name .. ".log" end
  -- Une scène de la liste de pickup_film.lua, reprise telle quelle sauf son film.
  local function from(name)
    for _, s in ipairs(t.scenes) do
      if s.name == name then
        local copy = {}
        for k, v in pairs(s) do copy[k] = v end
        copy.out = out(name)
        return copy
      end
    end
    error("scène introuvable dans pickup_film.lua : " .. name)
  end
  -- Le film type « pistolet » du balayage (mêmes champs que la scène qu'il fabrique).
  local function sweep_gun(sheet)
    local kind = t.sweep.gun
    return { name = "gun_" .. sheet, out = out("gun_" .. sheet), gun = sheet, ours = kind.ours,
      foe = kind.foe, script = kind.script }
  end
  return {
    sweep_gun("gun001"),
    sweep_gun("gun017"),
    from("laser_vol"),
    from("laser_arret"),
    from("dragon_caisse"),
    {
      -- Le bord de la caisse est en x = −7,14 ; un Robo qui marche contre elle s'arrête en
      -- −11,166 (EXP-018, relevé 1). Posé à −11,3 et poussé un instant vers elle.
      name = "canon_caisse",
      out = out("canon_caisse"),
      ours = at(-11.3, 0),
      foe = at(40, 0),
      script = function()
        play("repos", {}, 10)
        play("pousse", { Right = true }, 6)
        play("arrêt", {}, 10)
        play("B contre la caisse", B, 2)
        play("vol", {}, 60)
        play("B contre la caisse 2", B, 2)
        play("vol 2", {}, 60)
        play("saut", A, 2)
        play("montée", {}, 6)
        play("B en l'air", B, 2)
        play("vol en l'air", {}, 150)
      end,
    },
    from("charge"),
    from("charge_loin"),
    {
      -- Le mur gauche (x = −80) est le contour de l'arène (EXP-018, relevé 4 : « saut contre
      -- le mur », contour en l'air avec rebond). Gauche ≈ −x (caméra de l'arène de test).
      name = "kabe",
      out = out("kabe"),
      ours = at(-66, 15),
      foe = at(40, 15),
      script = function()
        play("repos", {}, 10)
        play("saut vers le mur", { Left = true, A = true }, 24)
        play("contre le mur", { Left = true }, 30)
        play("repos 2", {}, 20)
        play("retour", { Right = true }, 16)
        play("repos 3", {}, 20)
        play("saut", A, 12)
        play("relâche", {}, 6)
        play("airdash vers le mur", { Left = true, A = true }, 2)
        play("airdash", { Left = true }, 40)
        play("repos 4", {}, 30)
        play("retour 2", { Right = true }, 16)
        play("repos 5", {}, 20)
        play("grand saut vers le mur", { Left = true, A = true }, 30)
        play("chute contre le mur", { Left = true }, 60)
        play("repos 6", {}, 40)
      end,
    },
    {
      -- Rangée z = 15, à 40 (comme les scènes de l'attaque chargée) : les balles de GU_DUMMY
      -- touchent dans leur 1ʳᵉ tranche (13 pas à 4,4 : usure 280). L'adversaire tire une salve
      -- toutes les 68 images (recharge 20 pas après la 3ᵉ balle) ; nous, B toutes les 6 images.
      name = "surcharge",
      out = out("surcharge"),
      gun = "gun023",
      ours = at(-70, 15),
      foe = at(-30, 15),
      script = function()
        play("repos", {}, 10)
        play("B et B adverse 1", B, 2, t.FOE_B)
        for k = 1, 3 do
          for j = 1, 11 do
            play("après B " .. k .. "." .. j, {}, 4)
            play("B " .. k .. "." .. j, B, 2)
          end
          play("B et B adverse " .. (k + 1), B, 2, t.FOE_B)
        end
        play("après", {}, 300)
      end,
    },
    from("fusion"),
  }
end

dofile("C:/hadron/tools/bizhawk-lua/pickup_film.lua")
