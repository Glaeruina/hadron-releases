-- Phase 9, EXP-038 : les sommets tels que la puce 3D (imitée par melonDS) les a éclairés.
-- ROM USA. Lancé par l'assistant.
--
-- Image : la vraie puce ne laisse pas relire la couleur qu'elle donne à chaque sommet. Mais
-- BizHawk l'imite avec melonDS, qui range tout dans un objet C++ : la table des sommets
-- transformés (position à l'écran, profondeur, couleur, coordonnées de texture) et celle des
-- polygones. On arrête l'émulateur à quelques images choisies et un petit programme Python
-- (gpu3d_read.py) lit cet objet directement dans la mémoire du processus EmuHawk.exe.
--
-- Pourquoi Python : la zone Lua « Waterbox PageData » ne contient qu'un octet d'état par page
-- de 4 Kio, pas la mémoire de melonDS ; aucune zone Lua ne montre l'objet GPU3D.
-- os.execute est bloquant : pendant que Python lit, l'émulateur ne bouge pas.
--
-- Scène : combat-depart.State, R (arène de test stage018), attente du mode 4 de la caméra,
-- 30 images de repos, puis notre Robo marche à droite (croix tenue) 100 images ; relevé aux
-- images de marche 10, 30, 50, 70, 90 (variable VERTEX_AT pour en choisir d'autres).
--
-- Moment du relevé (melonDS, GPU.cpp) : une image BizHawk = lignes 0 à 262. À la ligne 192,
-- SWAP_BUFFERS demandé → la liste des polygones envoyés pendant l'image devient la liste
-- « à dessiner » (RenderPolygonRAM, triée) ; à la ligne 215 elle est dessinée ; l'écran de
-- l'image SUIVANTE la montre. Le relevé à la fin de l'image N décrit donc l'écran de N + 1.
--
-- Sortie : traces/vertex_probe.log (champs séparés par « ; »)
--   #;repère;image
--   I;image;nos x,y,z (S + 0x70);ceux de l'adversaire;notre état S + 0x48
--   F;image;adresse GPU3D;gardée/cherchée;banc courant;polygones dessinés;polygones et
--     sommets du banc en cours;FlushAttributes;DISP3DCNT;DISP3DCNT du dessin;viewport (6);
--     PolygonMode
--   L;image;(direction tournée et retournée sur 11 bits ;couleur 5 bits ;réciproque
--     spéculaire) × 4 lampes;matériau courant diffuse;ambiante;spéculaire;émission;
--     table de brillance utilisée;table;POLYGON_ATTR en attente;en cours;dernière couleur;
--     dernière normale;matrice des directions (16)
--   Y;image;rang dans la liste dessinée;rang d'envoi dans le banc;banc;POLYGON_ATTR;
--     TEXIMAGE_PARAM;PLTT_BASE;nb de sommets;translucide;face vue;type;tampon W;
--     masque d'ombre;ombre
--   W;image;rang du polygone;n° du sommet;rang dans la table;x écran;y écran (0 en haut);
--     Z final (24 bits);W final;couleur 5 bits r,g,b (Color >> 12);bits bas de Color
--     (FFF sauf sommet coupé, couleur interpolée);FinalColor (forme interne du dessin :
--     (c << 4) + 0xF si c ≠ 0);s;t (TexCoords, 12.4);coupé;position après la matrice de
--     découpe x,y,z,w;position fine x,y (4 bits de fraction)
--   #;suivante;N + 1, puis les lignes F et L de l'image N + 1 (le banc a-t-il changé ?)
--   Erreurs de Python : traces/vertex_probe.err
--   (Python : C:\Python315\python.exe, ou VERTEX_PYTHON ; appel commun dans gpu3d.lua.)
-- Captures : traces/vertex_probe_<N>.png = écran de l'image N + 1 (celui du relevé N),
--            traces/vertex_probe_<N>_avant.png = écran de l'image N (relevé N − 1).
-- Lancement (après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" --fullscreen "--lua=C:/hadron/tools/bizhawk-lua/vertex_probe.lua" "C:/hadron/rom/cra-usa.nds"

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/vertex_probe.log"
local SHOTS = "C:/hadron/traces/vertex_probe_"
-- gpu3d_read(mode, journal, étiquette, erreurs) : l'appel du lecteur Python (gpu3d.lua).
dofile("C:/hadron/tools/bizhawk-lua/gpu3d.lua")
local OUT_WIN = "C:\\hadron\\traces\\vertex_probe.log"
local ERR_WIN = "C:\\hadron\\traces\\vertex_probe.err"
local BUS = "ARM9 System Bus"
local S = 0x021C0248
local S2 = 0x021C3D14
local AT = VERTEX_AT or { 10, 30, 50, 70, 90 }
local WALK = 100

-- Le journal est rouvert à chaque écriture : Python y ajoute ses lignes entre deux.
local function write(...)
  local f = assert(io.open(OUT, "a"))
  f:write(table.concat({ ... }, ";"), "\n")
  f:close()
end
local function read_gpu(mode, tag)
  local ok = gpu3d_read(mode, OUT_WIN, tag, ERR_WIN)
  if not ok then write("#", "erreur Python", tag) end
end
local function pos(s)
  return table.concat({ memory.read_s32_le(s + 0x70, BUS), memory.read_s32_le(s + 0x74, BUS),
    memory.read_s32_le(s + 0x78, BUS) }, ",")
end

local f = assert(io.open(OUT, "w")); f:close()
f = assert(io.open(ERR_WIN:gsub("\\", "/"), "w")); f:close()

-- Attente du combat : la caméra passe en mode 1 puis en mode 4 (comme les films).
local mode, seen_one = nil, false
event.on_bus_exec(function()
  mode = emu.getregister("ARM9 r1")
  if mode == 1 then seen_one = true end
end, 0x020E8E64, "Modes")

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
joypad.set({ R = true }); emu.frameadvance()
joypad.set({ R = true }); emu.frameadvance()
local waited = 0
while not (seen_one and mode == 4) and waited < 900 do
  emu.frameadvance()
  waited = waited + 1
end
for _ = 1, 30 do emu.frameadvance() end
write("#", "marche", emu.framecount())

local wanted = {}
for _, k in ipairs(AT) do wanted[k] = true end
local pending = nil
for k = 1, WALK do
  joypad.set({ Right = true })
  emu.frameadvance()
  local n = emu.framecount()
  if pending then
    -- Image N + 1 : son écran montre le relevé N.
    client.screenshot(SHOTS .. pending .. ".png")
    write("#", "suivante", n)
    read_gpu("head", n)
    pending = nil
  end
  if wanted[k] then
    client.screenshot(SHOTS .. n .. "_avant.png")
    write("I", n, pos(S), pos(S2), memory.read_s32_le(S + 0x48, BUS))
    read_gpu("dump", n)
    pending = n
  end
end
write("#", "fin", emu.framecount())
client.exit()
