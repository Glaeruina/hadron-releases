-- Phase 11, écran-titre, partie g1 (EXP-068) : les films VX et les logos, depuis l'allumage,
-- sans aucune touche. La rotation des démos joue d'elle-même le film n° 3 (MOV002) vers
-- l'image 11 615 (EXP-068, f-a), puis le film d'ouverture (MOV007) rejoue. ROM USA. Lancé par
-- L'assistant avec une configuration de BizHawk à part (mkconfig.py : dossier des sauvegardes à soi,
-- toutes les commandes du PC déliées).
--
-- Image : un juge qui regarde par-dessus l'épaule du décodeur. Pour chaque image du film, on
-- garde ce qu'il a lu (la position dans le flux à chaque macrobloc), ce qu'il a peint (les plans
-- Y et UV) et ce qu'il a envoyé à l'écran (le RGB555). Notre décodeur sera comparé à chaque
-- étage : le premier écart dit où chercher.
--
-- Sortie (dossier <HADRON_OUT>, à créer avant ; images comptées depuis l'allumage) :
--   screens.log, <image>.png       les deux écrans aux images de HADRON_SHOTS (screens.lua)
--   probe2d.log, movie_<N>/        l'état 2D aux images de HADRON_PROBE (probe2d.lua)
--   movie.log :
--     L;image / l;image                 CompanyLogosRun (0x0211AE8C) : entrée / retour
--     M;image;film;sautable;haut;bas    MoviePlayerRun (0x02046BD8) : entrée (n° de passage m
--                                       = rang de la ligne M, à partir de 0 ; chemins lus)
--     Q;image;rendu                     MoviePlayerRun : retour
--     T;image;54 mots du MoviePlayer    MoviePlayerStep (0x02045F44) : entrée (hexa)
--     t;image;rendu                     MoviePlayerStep : retour
--     N;image;écran;n° d'image (+0xF8)  VxPlayerReadNextFrame (0x0214A8AC) : entrée
--     D;image;écran;rang;octets du flux;luma;chroma;réf 1 l, c;réf 2 l, c;réf 3 l, c
--                                       VxFrameDecodeMacroblocks (0x01FF8640) : entrée ; rang =
--                                       rang de l'image dans yuv_<m>_<écran>.bin
--     d;image;écran;octets consommés    sa sortie (0x01FF87A4)
--     R;image;écran;rang;destination;pas en octets;largeur;hauteur
--                                       VxFrameToRgb555 (0x01FFE020) : rang dans rgb_<m>_<écran>.bin
--     C;image;r0;r1;r2 / S;image;r0;r1  SoundCuePlay / SoundCommonSePlay, pendant un film
--     B;image;MASTER_BRIGHT A;B;DISPCNT A;B;POWCNT1   à chaque fin d'image
--     F;image                           fin d'image du jeu (0x0204004C)
--   mb.log : une ligne par macrobloc, à l'entrée de VxBlock16x16Dispatch (0x01FF872C) :
--     m;écran;rang;r1 (pointeur du flux);r2 (bits restants);r3 (tampon);r4 (position x + y×0x100);
--     r11;ip (vecteur prédit)
--   yuv_<m>_<écran>.bin : par image, le plan Y (256 × hauteur) puis UV entrelacé (256 × hauteur/2)
--   rgb_<m>_<écran>.bin : par image, largeur × hauteur pixels RGB555 (2 octets, petit-boutiste)
--   dtcm.bin : 0x027E0000 à 0x027E4000, à la première conversion (les tables de couleur)
-- Écran : U (haut) ou D (bas), d'après les lecteurs VX du MoviePlayer (+0x28, +0x2C).
-- Lancement (sans --load-state : l'allumage) :
--   HADRON_OUT=C:/hadron/traces/movies/g1/ HADRON_FRAMES=12900
--   HADRON_SHOTS=… HADRON_PROBE=…
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--config=<copie de config.ini>"
--   "--lua=C:/hadron/tools/bizhawk-lua/movie_film.lua"
--   "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")

local base = emu.framecount()
local at = {}
for n in (os.getenv("HADRON_PROBE") or ""):gmatch("%d+") do at[#at + 1] = base + tonumber(n) end

local log = assert(io.open(DIR .. "movie.log", "w"))
local mb = assert(io.open(DIR .. "mb.log", "w"))
log:write("#;départ;", base, "\n")

local function f() return emu.framecount() - base end
local function r(n) return emu.getregister("ARM9 r" .. n) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function cstr(a)
  local t = {}
  for k = 0, 63 do
    local c = memory.read_u8(a + k, BUS)
    if c == 0 then break end
    t[#t + 1] = string.char(c)
  end
  return table.concat(t)
end
-- ov003 partage ses adresses avec ov000 : une entrée ne compte que si elle vient de main (lr).
local function from_main() local lr = r(14); return lr >= 0x02000000 and lr < 0x020C0000 end
-- Un crochet posé sur l'adresse de retour (lr), retiré à son premier passage.
local function on_return(name, fn)
  local key
  key = event.on_bus_exec(function()
    fn()
    event.unregisterbyid(key)
  end, r(14) & 0xFFFFFFFE, name)
end

-- Une zone de mémoire ajoutée à un fichier binaire, par morceaux (string.char a une limite).
local function dump(file, addr, len)
  local bytes = memory.read_bytes_as_array(addr, len, BUS)
  for k = 1, len, 4096 do
    file:write(string.char(table.unpack(bytes, k, math.min(k + 4095, len))))
  end
end

local run = -1          -- n° de passage dans MoviePlayerRun
local in_movie = false  -- entre l'entrée et le retour de MoviePlayerRun (ov003, pas ov000)
local player = nil      -- le MoviePlayer en cours
local files = {}        -- fichiers binaires ouverts, par nom
local count = {}        -- images déjà rangées, par nom
local function bin(name)
  if not files[name] then
    files[name] = assert(io.open(DIR .. name, "wb"))
    count[name] = 0
  end
  return files[name]
end
local function screen_of(vx)
  if player and vx == u32(player + 0x28) then return "U" end
  if player and vx == u32(player + 0x2C) then return "D" end
  return "?"
end

-- Les accroches du film ne sont posées que pendant MoviePlayerRun : chaque accroche coûte à
-- chaque instruction, et les démos de combat (≈ 11 000 images) n'en ont pas besoin.
-- HADRON_MOVIE_LIGHT=1 (12.4 c3, EXP-073) : seulement la logique du lecteur (M, Q, T, t, C, S, B,
-- F), sans le décodage (N, D, d, R, mb.log, yuv, rgb), déjà jugé en g3.
local LIGHT = os.getenv("HADRON_MOVIE_LIGHT") == "1"
local decode_hooks = {
  MovieFilmRead = true, MovieFilmDecode = true, MovieFilmMacroblocks = true, MovieFilmMb = true,
  MovieFilmMacroblocksEnd = true, MovieFilmBlit = true, MovieFilmRgb = true,
}
local film_hooks, armed = {}, {}
local function hook(fn, addr, name)
  if LIGHT and decode_hooks[name] then return end
  film_hooks[#film_hooks + 1] = { fn, addr, name }
end
local function arm()
  for _, h in ipairs(film_hooks) do armed[#armed + 1] = event.on_bus_exec(h[1], h[2], h[3]) end
end
local function disarm()
  for _, id in ipairs(armed) do event.unregisterbyid(id) end
  armed = {}
end

event.on_bus_exec(function()
  if not from_main() then return end
  log:write("L;", f(), "\n")
  on_return("MovieFilmLogosBack", function() log:write("l;", f(), "\n") end)
end, 0x0211AE8C, "MovieFilmLogos")

event.on_bus_exec(function()
  run = run + 1
  player = nil
  in_movie = true
  arm()
  log:write("M;", f(), ";", r(2), ";", r(3), ";", cstr(r(0)), ";", cstr(r(1)), "\n")
  on_return("MovieFilmRunBack", function()
    log:write("Q;", f(), ";", r(0), "\n")
    player = nil
    in_movie = false
    disarm()
  end)
end, 0x02046BD8, "MovieFilmRun")

hook(function()
  player = r(0)
  local t = { "T", f() }
  for k = 0, 0xD4, 4 do t[#t + 1] = hex(u32(player + k)) end
  log:write(table.concat(t, ";"), "\n")
  on_return("MovieFilmStepBack", function() log:write("t;", f(), ";", r(0), "\n") end)
end, 0x02045F44, "MovieFilmStep")

hook(function()
  if not in_movie then return end
  log:write("N;", f(), ";", screen_of(r(0)), ";", u32(r(0) + 0xF8), "\n")
end, 0x0214A8AC, "MovieFilmRead")

-- L'écran du décodage en cours : VxPlayerDecodeFrame (0x0214A60C) reçoit le lecteur VX.
local decoding = "?"
hook(function() if in_movie then decoding = screen_of(r(0)) end end, 0x0214A60C, "MovieFilmDecode")

local cur = nil         -- nom du fichier YUV de l'image en cours de décodage
local planes = nil      -- adresses et taille des plans de l'image en cours
hook(function()
  local d = r(0)
  cur = "yuv_" .. run .. "_" .. decoding .. ".bin"
  bin(cur)
  local h = u32(d + 0x7C)
  planes = { u32(d + 0x1C), u32(d + 0x20), h }
  local t = { "D", f(), decoding, count[cur], hex(u32(d)), hex(planes[1]), hex(planes[2]) }
  for k = 0x04, 0x18, 4 do t[#t + 1] = hex(u32(d + k)) end
  t[#t + 1] = u32(d + 0x78)
  t[#t + 1] = h
  log:write(table.concat(t, ";"), "\n")
end, 0x01FF8640, "MovieFilmMacroblocks")

hook(function()
  if not cur then return end
  mb:write(table.concat({ decoding, count[cur], hex(r(1)), r(2), hex(r(3)), hex(r(4)),
    hex(r(11)), hex(r(12)) }, ";"), "\n")
end, 0x01FF872C, "MovieFilmMb")

hook(function()
  if not cur then return end
  -- r0 = octets consommés du flux (calculés juste avant, 0x01FF879C).
  log:write("d;", f(), ";", decoding, ";", r(0), "\n")
  local file = files[cur]
  dump(file, planes[1], 0x100 * planes[3])
  dump(file, planes[2], 0x100 * planes[3] // 2)
  count[cur] = count[cur] + 1
  cur = nil
end, 0x01FF87A4, "MovieFilmMacroblocksEnd")

-- VxPlayerBlitFrame (0x0214A56C) reçoit le lecteur VX : l'écran de la conversion qui suit.
local blitting = "?"
hook(function() if in_movie then blitting = screen_of(r(0)) end end, 0x0214A56C, "MovieFilmBlit")

local dtcm_done = false
hook(function()
  local p = r(0)
  local dst, pitch, w, h = u32(p + 8), u32(p + 0xC), u32(p + 0x10), u32(p + 0x14)
  local name = "rgb_" .. run .. "_" .. blitting .. ".bin"
  bin(name)
  log:write(table.concat({ "R", f(), blitting, count[name], hex(dst), pitch, w, h }, ";"), "\n")
  if not dtcm_done then
    local file = assert(io.open(DIR .. "dtcm.bin", "wb"))
    dump(file, 0x027E0000, 0x4000)
    file:close()
    dtcm_done = true
  end
  on_return("MovieFilmRgbBack", function()
    local file = files[name]
    for y = 0, h - 1 do dump(file, dst + y * pitch, 2 * w) end
    count[name] = count[name] + 1
  end)
end, 0x01FFE020, "MovieFilmRgb")

hook(function()
  if player then log:write("C;", f(), ";", r(0), ";", r(1), ";", r(2), "\n") end
end, 0x02035EA0, "MovieFilmCue")
hook(function()
  if player then log:write("S;", f(), ";", r(0), ";", r(1), "\n") end
end, 0x0203609C, "MovieFilmSe")
event.on_bus_exec(function() log:write("F;", f(), "\n") end, 0x0204004C, "MovieFilmFrameEnd")
event.onframeend(function()
  log:write("B;", f(), ";", memory.read_u16_le(0x0400006C, BUS), ";",
    memory.read_u16_le(0x0400106C, BUS), ";", hex(u32(0x04000000)), ";", hex(u32(0x04001000)),
    ";", memory.read_u16_le(0x04000304, BUS), "\n")
end, "MovieFilmBright")

local exit = client.exit
client.exit = function()
  log:close()
  mb:close()
  for _, file in pairs(files) do file:close() end
  exit()
end

FILM_SCENE = "movie"
PROBE2D_AT = { movie = at }
PROBE2D_DIR = DIR
PROBE2D_LIBRARY = true
dofile("C:/hadron/tools/bizhawk-lua/probe2d.lua")
dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
