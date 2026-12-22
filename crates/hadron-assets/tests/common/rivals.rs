//! L'après-jeu, AJ3 : les rivaux relevés par `tools/bizhawk-lua/rival_releve.sh`, partagés par
//! les juges de la logique (`teleport_scenes`) et des images (`teleport_frames`) : chacun a deux
//! relevés, `rival_<nom>_no` (le refus) et `rival_<nom>_yes` (la condition posée, le combat) ;
//! Liv et l'AIRS de MUSOH n'ont que le second (leur refus est celui de Haji et de MUSOH).
//! AJ4, le sous-sol : les six combats des données de Greybaum, les trois combats libres du hall
//! (`free…`, l'acceptation seule) et la porte de `ura_general_house` (`door`, sans combat :
//! `ITM15` ouvre le passage vers `s_sta_hall`).
//! AJ5, les quêtes et Lunax : le café de Polly (ses trois ingrédients, puis Polly), la fillette
//! et son père, Lunax (sa scène entière ; `lunaxno` : le « non » à sa première question).
//! AJ6, les combats libres du jour 21 (`eve_freebattle09`, l'acceptation seule) :
//! `fb<carte>_<n° de script>` ; le cache-cache de l'école (`hide0` à `hide3`, v[0x92] de 0 à 3 :
//! `hide3` traverse les deux combats `cmd112`) ; le cadeau du président (`president` : `neo_2f`,
//! la classe 15) et celui du guide des missions (`guide` : `sta_lobby`, les cinq groupes réussis).

pub const RIVALS: [&str; 67] = [
    "ban",
    "cat",
    "jin",
    "hugh",
    "lenny",
    "koh",
    "teu",
    "fuka",
    "deka",
    "michi",
    "ibuki",
    "elsa",
    "yuuji",
    "tomo",
    "tama",
    "hina",
    "sean",
    "pete",
    "haji",
    "liv",
    "musoh",
    "musoh_airs",
    "door",
    "sling",
    "cleaver",
    "kindjal",
    "scythe",
    "hadron",
    "last",
    "free110",
    "free112",
    "free109",
    "beans",
    "milk",
    "sugar",
    "polly",
    "girl",
    "father",
    "lunax",
    "lunaxno",
    "fb0_12",
    "fb1_0e",
    "fb1_0f",
    "fb2_10",
    "fb2_11",
    "fb3_11",
    "fb3_10",
    "fb37_13",
    "fb37_14",
    "fb64_0d",
    "fb64_0e",
    "fb63_10",
    "fb63_11",
    "fb15_10",
    "fb7_0f",
    "fb9_14",
    "fb10_0d",
    "fb11_09",
    "fb33_15",
    "fb33_16",
    "fb33_17",
    "hide0",
    "hide1",
    "hide2",
    "hide3",
    "president",
    "guide",
];

/// Les relevés sans combat (la porte du sous-sol, les ingrédients du café, la fillette, le « non »
/// à Lunax, les trois premières cachettes, les deux cadeaux).
pub const NO_FIGHT: [&str; 11] = [
    "door",
    "beans",
    "milk",
    "sugar",
    "girl",
    "lunaxno",
    "hide0",
    "hide1",
    "hide2",
    "president",
    "guide",
];

/// La partie de départ de tous les relevés de rivaux, sans poke (celle du générateur
/// `teleport_scenes::a_rival_poke`) : l'argent et l'expérience que la fiche du bas montre encore
/// quand le relevé les a posés en mémoire après l'avoir dessinée (ELSA, MUSOH).
pub const BASE_GAME: &str = "traces/teleport/boss_gun_refused/releve/game.bin";

/// Les images encore fausses d'un relevé de rival : (relevé, première, dernière, raison). Deux
/// décisions, voir `DIORAMA_SCROLL` et `MOSAIC_BARS`.
pub const KNOWN: [(&str, i64, i64, &str); 8] = [
    ("lunax_yes", 446, 469, MOSAIC_BARS),
    ("lunax_yes", 745, 768, MOSAIC_BARS),
    ("lunax_yes", 904, 927, MOSAIC_BARS),
    ("lunax_yes", 1064, 1086, MOSAIC_BARS),
    ("president_yes", 1730, 1730, DIORAMA_SCROLL),
    ("president_yes", 1738, 1738, DIORAMA_SCROLL),
    ("president_yes", 1746, 1746, DIORAMA_SCROLL),
    ("president_yes", 1754, 1754, DIORAMA_SCROLL),
];

/// Le second diorama du président (`DIO15_6`, ouvert à la place de `DIO20_2`) : le défilement de
/// BG1 que la rotation range (`MenuModelScrollBgByYaw` → `SetBg1ScrollA`, en attente jusqu'au
/// VBlank suivant) paraît chez le jeu une image plus tôt que dans le premier (dès la seconde
/// image du tour qui le calcule ; une image sur huit en diffère). Relevé (`HADRON_PEEK`, EXP-074) :
/// les deux dioramas rangent la valeur à la même place du tour (sa première image, tours pairs) ;
/// l'écart vient du moment où la console l'applique dans l'image `[HYPOTHÈSE : la ligne de
/// l'écriture selon la durée du tour, une maquette sans animation étant plus légère]`. (Les
/// pixels du bord de la maquette : la mémoire vidéo laissée par `DIO20_2` et le tri des
/// translucides de l'aventure, corrigés le 2026-12-12.)
// décision (le développeur, 2026-12-12) : le minutage de la console dans l'image n'est pas
// imité (comme `READY_ARRIVAL` ou `WORD_AHEAD`) ; 4 images d'un seul cadeau de l'après-jeu.
pub const DIORAMA_SCROLL: &str = "second diorama : le défilement du fond une image plus tôt";

/// Les quatre mosaïques des déguisements de Lunax : le jeu montre en plus deux ou trois lignes
/// pleines de 21 pixels (x 183 à 206, y 112-113 et 128 à l'image 446) ; les fonds, les chibis et
/// la mosaïque elle-même sont identiques. Cause `[CRA][CONFIRMÉ M6-c0 : état 2D relevé aux
/// images 5, 300, 445, 446, probe2d.lua par teleport_draw.sh]` : les deux déguisements (sprites
/// 32 × 32 en 8 bits, mosaïque 3 × 3) commencent en y = 112 et 128, au milieu d'un bloc de la
/// grille de mosaïque ; leurs premières lignes lisent la rangée `(111 − 112) & 0xFF = 255` (et
/// 254), soit 31 rangées de tuiles plus loin en mémoire vidéo (`0x11F30`, `0x12338`), où restent
/// des octets écrits **avant le film** (présents dès l'image 5, inchangés ensuite : la partie du
/// jour 1 d'où part la téléportation). Notre rastériseur fait la même lecture ; seule la mémoire
/// diffère.
// décision : la mémoire vidéo des sprites laissée par les scènes d'avant n'est pas imitée (elle
// dépend de toute l'histoire de la console, et seule la mosaïque verticale de Lunax la montre) ;
// le juge nomme ces images.
pub const MOSAIC_BARS: &str =
    "mosaïque de Lunax : deux ou trois lignes de sprites en plus chez le jeu";
