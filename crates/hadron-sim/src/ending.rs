//! La caméra de la scène de fin du combat (Phase 9, EXP-041) : après le verdict, le jeu montre
//! notre Robo seul dans l'arène, vainqueur ou vaincu.
//!
//! Image : la caméra est au bout d'un bras invisible qui bouge (le rail : os `msh_camera` de
//! `stage/stageNNN_WIN.lz` en victoire, `stage/stageXXX_DOW.lz` en défaite, comme l'intro du
//! lancement). En victoire, une fois le bras au bout de sa course, la caméra glisse encore en
//! 16 pas jusqu'à une place réglée d'après la taille de notre Robo, devant lui. En défaite, le
//! bras monte à la verticale du Robo couché ; sa hauteur est mise à l'échelle du Robo.
//!
//! Code lu dans le désassemblage permanent (programme principal) `[CRA][code lu ; CONFIRMÉ
//! EXP-041, relevé 3]` : mise en scène `0x0200D684` (une fois par pas de la scène), préparation
//! `0x0200DDB0`, cadrage `0x020F5F14` (overlay 0).

use crate::sound::{CommonSound, EndMusic, Music, SoundRequest, StepSounds};
use hadron_fx::{Fx32, Vec3};

use crate::camera::IntroPath;
use crate::garage::top::Sprite;

/// Le cadrage de notre Robo, tiré de sa « taille » (`body + 0x24`, recopiée en
/// `scène + 0x215C` par `0x0200E114` ; 12,8 pour `SP_07`) par `0x020F5F14` (overlay 0) :
/// la caméra finale se tient à `distance` devant lui et vise à `aim_height` au-dessus de ses
/// pieds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Framing {
    /// `scène + 0x2140` : `FX_Div(arrondi(taille × 1,1875), FX_Div(0,5 ; 0,866))`, soit la taille
    /// × 1,1875 / tan 30°.
    pub distance: Fx32,
    /// `scène + 0x2148 − y de la place` : la moitié de la taille (division entière).
    pub aim_height: Fx32,
}

impl Framing {
    /// Le cadrage d'un Robo de taille `size`.
    pub fn of(size: Fx32) -> Self {
        let h = i64::from(size.raw());
        // `umull` + `mla` : le produit sur 64 bits, arrondi (+0x800) puis décalé de 12.
        let tall = Fx32::from_raw(((h * 0x1300 + 0x800) >> 12) as i32);
        let tan30 = Fx32::from_raw(0x800).div(Fx32::from_raw(0xDDB));
        Self {
            distance: tall.div(tan30),
            aim_height: Fx32::from_raw(size.raw() / 2),
        }
    }
}

/// L'étape de la caméra de fin (`scène + 0x2164`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// 0 : le bras parcourt son animation, une image par pas.
    Rail,
    /// 1 (victoire) : la glissade de 16 pas vers la place finale ; `n` = pas déjà faits
    /// (`scène + 0x2168`).
    Glide { n: i32 },
    /// 2 : immobile, recalculée à chaque pas depuis le bout du rail.
    Still,
}

/// La caméra de la scène de fin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EndCamera {
    pub stage: Stage,
    /// L'image du rail (l'objet d'animation de `msh_camera`), +1,0 par pas.
    pub clock: Fx32,
    /// Le bloc caméra de la scène (`scène + 0x2094`) : œil, point visé, haut.
    pub eye: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    /// Défaite (verdict 4, `scène + 0x2138`) : le rail est posé sur le Robo couché.
    pub defeat: bool,
    /// La place du Robo (`scène + 0x2150`) : (0 ; 14 ; 0) dans `stage001`.
    pub spot: Vec3,
    pub framing: Framing,
    /// Le pas de la glissade (`scène + 0x216C` en profondeur, `+0x2170` en hauteur).
    glide: (Fx32, Fx32),
}

/// Le nombre de pas de la glissade de victoire.
const GLIDE_STEPS: i32 = 16;

impl EndCamera {
    /// La caméra au début de la scène : rail à l'image 0. L'œil et le point visé d'avant le
    /// premier pas (ceux de la préparation) ne servent pas : le premier pas les remplace.
    pub fn new(defeat: bool, spot: Vec3, framing: Framing) -> Self {
        Self {
            stage: Stage::Rail,
            clock: Fx32::ZERO,
            eye: Vec3::ZERO,
            target: Vec3::ZERO,
            up: Vec3::new(Fx32::ZERO, Fx32::ONE, Fx32::ZERO),
            defeat,
            spot,
            framing,
            glide: (Fx32::ZERO, Fx32::ZERO),
        }
    }

    /// La hauteur visée finale (`scène + 0x2148`) : la place du Robo + la moitié de sa taille.
    fn aim_y(&self) -> Fx32 {
        self.spot.y + self.framing.aim_height
    }

    /// L'œil et le point visé au bout du bras, à l'image `frame` du rail ; le haut que rend
    /// aussi le rail va dans une variable locale du jeu (`sp + 0x10`) et ne sert pas.
    fn on_rail(&mut self, rail: &IntroPath, frame: Fx32) {
        (self.eye, self.target) = rail.eye_and_target(frame);
    }

    /// La fin de chaque pas (`0x0200DA6C`–`0x0200DAD4`) : si le regard (`œil − visé`, non nul,
    /// normalisé) est exactement vertical (y = ±1,0), le haut devient
    /// `normaliser(0 ; 0xF00 ; −0x100)` (sinon la caméra ne saurait pas où est le haut) ;
    /// sinon il reste ce qu'il était ((0 ; 1,0 ; 0) au départ).
    fn settle_up(&mut self) {
        let look = self.eye - self.target;
        if look == Vec3::ZERO {
            return;
        }
        let y = look.normalize().y;
        if y == Fx32::ONE || y == -Fx32::ONE {
            self.up = Vec3::from_raw([0, 0xF00, -0x100]).normalize();
        }
    }

    /// Défaite (`0x0200D7CC`–`0x0200D830`, `0x0200DA04`–`0x0200DA68`) : la hauteur de l'œil
    /// est multipliée par `distance / 42,0` (produit arrondi), l'œil est posé sur le Robo
    /// (+ sa place), et le point visé suit (même direction qu'au bout du bras).
    fn lay_down(&mut self) {
        let direction = self.target - self.eye;
        let scale = self.framing.distance.div(Fx32::from_int(42));
        let y = (i64::from(scale.raw()) * i64::from(self.eye.y.raw()) + 0x800) >> 12;
        self.eye.y = Fx32::from_raw(y as i32);
        self.eye += self.spot;
        self.target = self.eye + direction;
    }

    /// Un pas de la mise en scène (`0x0200D684`).
    pub fn step(&mut self, rail: &IntroPath) {
        self.move_along(rail);
        self.settle_up();
    }

    fn move_along(&mut self, rail: &IntroPath) {
        match self.stage {
            Stage::Rail => {
                // L'image avance ; au bout : la glissade (victoire, image arrêtée au bout) ou
                // l'immobilité (défaite). La caméra est prise au rail à ce même pas.
                self.clock += Fx32::ONE;
                if self.clock >= rail.end() {
                    if self.defeat {
                        self.stage = Stage::Still;
                    } else {
                        self.clock = rail.end();
                        self.stage = Stage::Glide { n: 0 };
                    }
                }
                self.on_rail(rail, self.clock);
                if self.defeat {
                    self.lay_down();
                }
            }
            Stage::Glide { n } => {
                if n == 0 {
                    let sixteen = Fx32::from_int(GLIDE_STEPS);
                    let dz = (self.eye.z - self.spot.z - self.framing.distance).div(sixteen);
                    let dy = (self.eye.y - self.aim_y()).div(sixteen);
                    self.glide = (dz, dy);
                }
                if n >= GLIDE_STEPS {
                    self.stage = Stage::Still;
                } else {
                    self.slide(self.glide);
                    self.stage = Stage::Glide { n: n + 1 };
                }
            }
            Stage::Still => {
                self.clock = rail.end();
                self.on_rail(rail, self.clock);
                if self.defeat {
                    self.lay_down();
                } else {
                    // Tout l'écart d'un coup : l'œil arrive pile à sa place.
                    let dz = self.eye.z - self.spot.z - self.framing.distance;
                    let dy = self.eye.y - self.aim_y();
                    self.slide((dz, dy));
                }
            }
        }
    }

    /// L'œil et le point visé reculent de `dz` en profondeur et de `dy` en hauteur.
    fn slide(&mut self, (dz, dy): (Fx32, Fx32)) {
        self.eye.z -= dz;
        self.target.z -= dz;
        self.eye.y -= dy;
        self.target.y -= dy;
    }
}

/// Le verdict du combat (`[info + 0x60]`, EXP-023 : 2 victoire, 3 et 4 défaite, 5 égalité).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Victory,
    Defeat,
    Draw,
}

/// La pose de fin de notre Robo, une case de sa fiche `perform/body_motion_hi/<corps>.bin`
/// (cases de 32 octets : 0 `WIN_SF`, 1 `WIN_SP07`, 2 `DRAW_M`, 3 `DOWN_M` pour `SP_07`).
///
/// Choix de la préparation (`0x0200E1B8`) : en victoire, numéro `tirage(2) + 5` (le générateur
/// du combat, `0x0203FF74`) ; en défaite, 7 ; sinon, 8. Puis `0x020F6B4C` (overlay 0) : 5 →
/// case 0, 6 → case 1, 7 → case 3, 8 → case 2, jouées sans boucle `[CRA][code lu]`.
pub fn end_pose_slot(verdict: Verdict, rand: &mut crate::Rand) -> usize {
    match verdict {
        Verdict::Victory => usize::from(rand.draw(2)),
        Verdict::Defeat => 3,
        Verdict::Draw => 2,
    }
}

/// L'horloge de la pose de fin (premier mot de l'objet d'animation pointé par `Robo + 0x293C`)
/// `[CRA][CONFIRMÉ EXP-041]` (relevé `end_robot.lua`) : à l'image 0 pendant tout le trajet de la
/// caméra ; au pas où la caméra s'immobilise, l'animation part (`0x0200DB14` → `0x020F6A98`)
/// et avance aussitôt de 1,0 ; puis de 1,0 par pas, sans boucle, bloquée juste avant sa fin
/// (`longueur − 1/4096` : la dernière image reste à l'écran).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EndPose {
    pub clock: Fx32,
    pub playing: bool,
    /// L'animation est arrivée au bout (drapeau 4 de son objet, posé par `0x02033190` quand
    /// l'image atteint la longueur et qu'elle est bloquée) `[CRA][code lu]`.
    pub ended: bool,
}

impl EndPose {
    /// Un pas, après celui de la caméra `camera` ; `length` = images de l'animation.
    pub fn step(&mut self, camera: &EndCamera, length: u16) {
        if !self.playing && camera.stage == Stage::Still {
            self.playing = true;
        }
        if self.playing {
            let end = Fx32::from_raw(i32::from(length) << 12);
            let next = self.clock + Fx32::ONE;
            if next >= end {
                self.clock = end - Fx32::from_raw(1);
                self.ended = true;
            } else {
                self.clock = next;
            }
        }
    }
}

/// Le grand mot de la fin, sur l'écran du haut (`battle/btl_res.lz`, cellule choisie par
/// `0x0200DD54` → `0x02060258` d'après le code du grand mot, EXP-041 palier A).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    /// Code 0 : « VICTORY » (`obj_win`).
    Victory,
    /// Code 1 : « DEFEAT » (`obj_lose`).
    Defeat,
    /// Code 2 : l'égalité (`obj_draw`).
    Draw,
    /// Code 3 : « PERFECT » (`obj_per`).
    Perfect,
}

impl Word {
    /// Le mot du verdict `verdict`, nos PV restants valant `our_hp` : « PERFECT » pour une
    /// victoire avec exactement 1 000 PV (constante `0x3E8`, `0x0200DDB0`)
    /// `[CRA][CONFIRMÉ EXP-041]` (palier A).
    pub fn of(verdict: Verdict, our_hp: i32) -> Self {
        match verdict {
            Verdict::Victory if our_hp == 1000 => Word::Perfect,
            Verdict::Victory => Word::Victory,
            Verdict::Defeat => Word::Defeat,
            Verdict::Draw => Word::Draw,
        }
    }

    /// Le nom de ses fichiers dans `battle/btl_res.lz` (`obj_per` → `obj_per.NCER`…).
    pub fn file_name(self) -> &'static str {
        match self {
            Word::Victory => "obj_win",
            Word::Defeat => "obj_lose",
            Word::Draw => "obj_draw",
            Word::Perfect => "obj_per",
        }
    }
}

/// La vitesse du logo de l'écran du bas, en 20.12 par pas : 0,375 pixel (`0x600`), mesurée
/// (voir [`Finale::lower_scroll`]).
const LOWER_SCROLL_SPEED: i32 = 0x600;

/// La durée du fondu du grand mot, en images (`[W + 0x20]` = `0x3C`, `0x02060328`).
pub const WORD_FADE_FRAMES: i32 = 60;

/// Le fondu du grand mot (`0x02060258` au départ, `0x02060104` à chaque pas)
/// `[CRA][code lu]` : un compteur d'images part de 0 et monte, à chaque pas de la scène, des
/// images écoulées depuis le pas d'avant (`0x0203DE68`), jusqu'à 60 ; le poids du mot suit une
/// courbe douce, `(1 + sin(−90° + 180° × compteur / 60)) / 2` (table du jeu, `0x02033798`) ;
/// EVA = poids × 31, EVB = 31 − EVA, écrits par `0x0203C820` dans `BLDALPHA` (avec `BLDCNT` =
/// `0x0340` : mélange, secondes cibles BG0 et BG1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WordFade {
    pub counter: i32,
    /// Le fondu court encore (`[W + 0x18]`).
    pub active: bool,
    /// Les poids écrits au dernier pas : EVA (le mot), EVB (dessous).
    pub eva: u16,
    pub evb: u16,
}

impl WordFade {
    /// Le départ : compteur à 0, poids (0 ; 31).
    pub fn start() -> Self {
        Self {
            counter: 0,
            active: true,
            eva: 0,
            evb: 31,
        }
    }

    /// Un pas de la scène, `elapsed` images après le précédent.
    pub fn step(&mut self, elapsed: i32) {
        if !self.active {
            return;
        }
        self.counter += elapsed;
        let weight = if self.counter > WORD_FADE_FRAMES {
            self.counter = WORD_FADE_FRAMES;
            self.active = false;
            0x1000
        } else {
            ease(self.counter, WORD_FADE_FRAMES)
        };
        self.eva = ((weight * 31) >> 12) as u16;
        self.evb = 31 - self.eva;
    }

    /// Le mot `BLDALPHA` : EVA en bits 0 à 4, EVB en bits 8 à 12.
    pub fn bldalpha(&self) -> u16 {
        self.eva | (self.evb << 8)
    }
}

/// La courbe douce de `0x02033798(n, total)` : l'angle `(n << 15) / total − 0x4000` (16 bits),
/// son sinus dans la table du jeu, puis `(sin + 1,0) / 2` (divisions signées, vers zéro).
/// Rend un poids de 0 à `0x1000` (1,0).
pub fn ease(n: i32, total: i32) -> i32 {
    let angle = (((n << 15) / total) as u16).wrapping_sub(0x4000);
    let sin = hadron_fx::Angle::from_raw(angle).sin().raw();
    (sin + 0x1000) / 2
}

/// Ce que le panneau des résultats affiche : les rangs (0 = S … 4 = D), le meilleur combo, la
/// mention « PERFECT », l'argent (en centimes) et l'expérience gagnés. Calculés par le jeu
/// d'après le combat (`0x020253C8`, EXP-041 pas C3a) ; notre calcul viendra au pas C3c.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Results {
    pub hp_rank: u8,
    pub time_rank: u8,
    pub combo: u16,
    pub perfect: bool,
    /// Des pièces illégales étaient équipées : mention « Illegal Parts Used » à la place de
    /// « PERFECT », expérience 0 (remise à 0 à la création du panneau, `0x020107A8`–
    /// `0x020107BC`), texte de l'expérience en couleur 2 `[CRA][code lu ; CONFIRMÉ EXP-041,
    /// relevé 10]`.
    pub illegal: bool,
    pub cash: u32,
    pub exp: u32,
}

/// Le panneau « BATTLE RESULTS » de l'écran du bas, tour par tour (un tour = un pas de la
/// scène) depuis son départ `[CRA][code lu ; CONFIRMÉ EXP-041, relevé 8]`.
///
/// Image : un tableau qu'on déplie, puis qu'on remplit ligne par ligne, avant de faire tourner
/// le compteur de la caisse.
///
/// Au tour t (0 = le tour du départ, `0x02010328`) :
/// - **le cadre s'ouvre** (BG2, `0x0203B9E4` → `0x0203B03C`) : compteur `2 (t + 1)`, borné à
///   10 ([`Panel::opening`]) ;
/// - t = 4 : titre, « Cash / Exp », ligne HP ; t = 14 : ligne TIME ; t = 25 : ligne COMBO ;
///   t = 36 : la mention « PERFECT » s'il y a lieu (relevé : 4, 14, 25, 36 ; le code lu dit
///   « tous les 10 tours » d'après un compteur qui se déclenche au 11ᵉ appel, `0x020102CC`) ;
/// - la mention arrive agrandie à 1,125, et revient à 1,0 sur la même courbe que le cadre, son
///   compteur montant de 2 par tour à partir de t = 38 ([`Panel::mention_scale`]) ;
/// - le comptage part au tour de la mention (t = 36 sans mention ; avec mention, 11 tours plus
///   tard, t = 47) : à chaque tour suivant, + 40 centimes et + 1 point d'expérience, chacun
///   bloqué à sa cible (`0x0200F760`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Panel {
    pub results: Results,
    /// Tours faits depuis le départ (0 au tour du départ).
    pub tours: u32,
    /// Sauté par A au tour même (`EndPanelSkip`) : affiché dans son état final, il n'est fini
    /// (état 14) qu'au tour suivant.
    pub fresh: bool,
    /// Sauté par A : les tours depuis le saut, qui mènent l'agrandissement de la mention ; elle
    /// repart de 1,125 comme à son arrivée `[CRA][CONFIRMÉ EXP-071 : captures de la récompense,
    /// 2645 à 2654]`.
    pub skipped_tours: Option<u32>,
    /// Le compteur de l'agrandissement de la mention : les images écoulées à chaque tour à
    /// partir de t = 38, ou depuis le saut (2 par tour d'ordinaire) ; voir
    /// [`Panel::mention_scale`].
    pub mention_counter: i32,
    /// Le panneau d'une mission (genre 6 de la scène de fin) ; `None` : le panneau ordinaire.
    pub mission: Option<MissionPanel>,
}

/// Le panneau d'une mission (`EndPanelStart`, genre 6 : états 7 à 10, puis 13 ou 14)
/// `[CRA][code lu ; CONFIRMÉ EXP-073 : captures des relevés mis_*]`.
///
/// Image : au lieu du bulletin de notes (HP, TIME, COMBO), un grand tampon en deux mots,
/// « MISSION » qui entre par la gauche et « COMPLETE » ou « FAILED » par la droite. Réussie :
/// la caisse compte la prime, puis A fait sortir. Ratée : le tampon reste 61 tours, le cadre se
/// referme et se rouvre sur « TRY AGAIN? ».
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MissionPanel {
    /// La mission est réussie (`P + 0x24`).
    pub won: bool,
    /// Les deux grands mots (`P + 0xE60`, `P + 0xF34`) : ils glissent de leur place de repos,
    /// hors de l'écran, à leur place montrée ([`MISSION_WORDS`]).
    pub words: [Sprite; 2],
    /// L'en-tête (« BATTLE RESULTS », « Cash / Exp », les gains) et les deux mots sont montrés.
    pub shown: bool,
    pub stage: MissionStage,
    /// A a été appuyé (`EndPanelSkip`, `P + 0x30`) pendant que le cadre s'ouvrait : à
    /// l'ouverture, le panneau prend d'un coup son état final (`EndPanelBackground` :
    /// `EndPanelShowFinalState`, `EndPanelStateSkipAhead`) : les gains à leur cible, l'état 9.
    pub skip: bool,
    /// Les images du tour d'avant : les sprites se voient un tour après leur calcul, les deux
    /// mots avancent donc des images du tour précédent `[CRA][vérifiée EXP-073 :
    /// mis_ready, un tour d'une image pendant le glissement]`.
    elapsed_before: i32,
}

/// L'état du panneau d'une mission (`P + 0x18`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissionStage {
    /// Le cadre s'ouvre (état 7).
    Opening,
    /// Les mots arrivent (état 8) : les appels faits d'`EndPanelTenTicks`.
    Shown(u32),
    /// Le comptage de l'argent et de l'expérience (état 9).
    Counting,
    /// Réussie : A fait sortir (état 14).
    Done,
    /// Ratée : « MISSION FAILED » reste (état 10), tours faits.
    Hold(u32),
    /// Le cadre se referme avant « TRY AGAIN? » (état 13, transition `0x800`) : tours faits.
    Closing(u32),
}

/// Les places des deux grands mots (20.12) : au repos, puis montrés
/// (`EndPanelMissionWordAInit`, `…AAnimate` ; `…BInit`, `…BAnimate`).
pub const MISSION_WORDS: [[(i32, i32); 2]; 2] = [
    [(-96 << 12, 48 << 12), (128 << 12, 48 << 12)],
    [(352 << 12, 96 << 12), (128 << 12, 96 << 12)],
];
/// Les tours entre l'arrivée des mots et le comptage (`EndPanelTenTicks(10)` : au 11ᵉ appel).
const MISSION_COUNT_AFTER: u32 = 10;
/// Les tours où « MISSION FAILED » reste (`EndPanelStateMissionFailedHold` : `0x3D`).
const MISSION_FAILED_HOLD: u32 = 61;
/// Les tours de la fermeture du cadre (transition `0x800`), avant que « TRY AGAIN? » ne
/// s'ouvre : le compteur du cadre redescend de 10 à 0 par pas de 2, puis le cadre de
/// « TRY AGAIN? » part `[CRA][CONFIRMÉ EXP-073 : captures de mis_time_lost, 3 077 à 3 089]`.
const MISSION_CLOSE_TOURS: u32 = 6;

impl MissionPanel {
    fn new(won: bool) -> Self {
        let word = |n: usize| {
            let (x, y) = MISSION_WORDS[n][0];
            Sprite::at(x >> 12, y >> 12, 0)
        };
        Self {
            won,
            words: [word(0), word(1)],
            shown: false,
            stage: MissionStage::Opening,
            skip: false,
            elapsed_before: 2,
        }
    }

    /// `EndPanelHeaderShow(1)`, `EndPanelMissionWordsShow(1)` : l'en-tête, et les deux mots
    /// lancés vers leur place (effet `0x400`).
    fn show(&mut self) {
        self.shown = true;
        for word in &mut self.words {
            word.effect(crate::garage::top::bits::IN);
        }
    }

    /// Un pas des glissements des deux mots (`EndPanelCount`), `elapsed` images après le tour
    /// d'avant.
    fn slide(&mut self, elapsed: i32) {
        let before = std::mem::replace(&mut self.elapsed_before, elapsed);
        for (word, [rest, shown]) in self.words.iter_mut().zip(MISSION_WORDS) {
            word.slide(rest, shown, before);
        }
    }

    /// Le son des deux mots : `0x26` réussie, `0x45` ratée.
    pub fn word_sound(&self) -> CommonSound {
        if self.won {
            CommonSound::MissionComplete
        } else {
            CommonSound::Useless
        }
    }
}

/// La durée d'une image de la console, en cycles du processeur à 33,513 982 MHz (263 lignes de
/// 2 130 cycles) `[DS][SOURCE GBATEK]`.
const FRAME_CYCLES: u64 = 560_190;
/// Les cycles par « milliseconde » de l'horloge du jeu : le temps écoulé vaut
/// `(ticks × 64) / 0x82EA` (compteur matériel `0x04000100` à 1/64 de la fréquence ; `0x82EA` =
/// 33 514) `[CRA][code lu]` (`0x0200D684`).
const CYCLES_PER_MS: u64 = 33_514;
/// Le moment où la préparation lit l'horloge (`0x020712C4`, rangée en `scène + 0x2184`), en
/// cycles depuis le début de l'image du verdict : 60,3 images. `[CRA][HYPOTHÈSE, hors d'atteinte : temps de chargement de la console ; mesurée
/// relevé 8]` : les deux départs relevés (verdict + 540 avec « PERFECT », + 480 sans) le placent
/// entre 59,4 et 61,2 images ; il dépend sans doute du temps de chargement de la scène.
const PREPARED_AT: u64 = 60 * FRAME_CYCLES + 3 * FRAME_CYCLES / 10;

/// Le panneau d'une victoire part-il au pas qui tombe à l'image `frame` (depuis le verdict) ?
/// Oui dès que **plus de** 8 000 ms (« PERFECT ») ou 7 000 ms se sont écoulées depuis la
/// préparation `[CRA][code lu ; CONFIRMÉ relevé 8]` (`0x0200D684`, seuils `0x1F40` et `0x1B58`).
pub fn panel_due(frame: u32, perfect: bool) -> bool {
    panel_due_since(frame, perfect, PREPARED_AT)
}

/// Comme [`panel_due`], la préparation tombée `prepared` cycles après le début de l'image du
/// verdict.
pub fn panel_due_since(frame: u32, perfect: bool, prepared: u64) -> bool {
    let threshold = if perfect { 8_000 } else { 7_000 };
    let cycles = (u64::from(frame) * FRAME_CYCLES).saturating_sub(prepared);
    // Le compteur matériel compte des paquets de 64 cycles.
    (cycles / 64 * 64) / CYCLES_PER_MS > threshold
}

/// Le moment de la préparation (en cycles depuis le début de l'image du verdict) quand le
/// panneau de l'arcade est créé `images` images après le verdict : la préparation lit l'horloge
/// 0,2 à 0,4 image après cette création `[CRA][mesuré EXP-073 : les cinq combats
/// d'arcade_win ; la création suit le verdict de 58 à 61 images selon le chargement]`.
pub fn prepared_after_arcade_panel(images: u32) -> u64 {
    u64::from(images) * FRAME_CYCLES + 3 * FRAME_CYCLES / 10
}

/// Les tours d'un panneau sauté par A : bien au-delà de la fin de tous ses effets (lignes,
/// mention, comptage jusqu'à 99 999 centimes).
const SKIPPED_TOURS: u32 = 1 << 20;

/// Les tours (depuis le départ du panneau) où arrivent les lignes HP, TIME, COMBO, puis la
/// mention.
const PANEL_ROWS: [u32; 3] = [4, 14, 25];
const PANEL_MENTION: u32 = 36;
/// Le comptage après la mention : 11 tours plus tard.
const PANEL_COUNT_AFTER_MENTION: u32 = 47;
/// Ce que le comptage ajoute à chaque tour : 40 centimes (`0x28`) et 1 point.
const CASH_PER_TOUR: u32 = 40;

impl Panel {
    /// Le départ du panneau (tour 0).
    pub fn start(results: Results) -> Self {
        Self {
            results,
            tours: 0,
            fresh: false,
            skipped_tours: None,
            mention_counter: 0,
            mission: None,
        }
    }

    /// Le départ du panneau d'une mission, réussie ou non (`EndPanelStart`, genre 6).
    pub fn start_mission(results: Results, won: bool) -> Self {
        Self {
            mission: Some(MissionPanel::new(won)),
            ..Self::start(results)
        }
    }

    /// Le panneau d'une mission sauté par A avant son départ (`EndPanelSkip`, genre 6) : le
    /// cadre ouvert, l'en-tête et les gains d'emblée, les deux mots lancés (ils glissent quand
    /// même), l'état 9 passé au tour même (14 si réussie, sinon 10 : « MISSION FAILED » reste
    /// 61 tours) `[CRA][code lu ; CONFIRMÉ EXP-073 : captures des relevés mis_*]`.
    ///
    /// `elapsed` : les images du pas où il paraît (les mots avancent au pas suivant de ces
    /// images-là, voir [`MissionPanel::elapsed_before`]).
    pub fn skipped_mission(results: Results, won: bool, elapsed: i32) -> Self {
        let mut mission = MissionPanel::new(won);
        mission.show();
        mission.slide(elapsed);
        mission.stage = if won {
            MissionStage::Done
        } else {
            MissionStage::Hold(0)
        };
        Self {
            mission: Some(mission),
            ..Self::skipped(results)
        }
    }

    /// Le panneau sauté par A avant son départ (`EndPanelSkip`, `0x02010474`) : lignes, mention
    /// et gains d'emblée dans leur état final, sans son `[CRA][code lu ; CONFIRMÉ EXP-071]`
    /// (récompense de `girlb` : A à l'image 2640, panneau complet à 2642, état 14 à 2644).
    pub fn skipped(results: Results) -> Self {
        Self {
            results,
            tours: SKIPPED_TOURS,
            fresh: true,
            skipped_tours: Some(0),
            mention_counter: 0,
            mission: None,
        }
    }

    /// Un tour de plus, de `elapsed` images (`FramesSinceLastTick` : 2 d'ordinaire).
    pub fn step(&mut self, elapsed: i32) {
        self.tours += 1;
        if self.skipped_tours.is_some() || self.tours > PANEL_MENTION + 1 {
            self.mention_counter += elapsed;
        }
        self.fresh = false;
        if let Some(n) = &mut self.skipped_tours {
            *n += 1;
        }
        self.mission_step(elapsed);
    }

    /// Le tour du panneau d'une mission, dans l'ordre d'`EndPanelUpdate` : le fond (le cadre
    /// ouvert : l'en-tête et les mots), les glissements, puis l'état.
    fn mission_step(&mut self, elapsed: i32) {
        let counted = self.shown_gain() == (self.results.cash, self.results.exp);
        let tours = self.tours;
        let Some(m) = &mut self.mission else {
            return;
        };
        if m.stage == MissionStage::Opening && tours >= PANEL_ROWS[0] {
            m.show();
            m.stage = if m.skip {
                MissionStage::Counting
            } else {
                MissionStage::Shown(0)
            };
        }
        m.slide(elapsed);
        m.stage = match m.stage {
            MissionStage::Shown(n) if n >= MISSION_COUNT_AFTER => MissionStage::Counting,
            MissionStage::Shown(n) => MissionStage::Shown(n + 1),
            MissionStage::Counting if counted && m.won => MissionStage::Done,
            MissionStage::Counting if counted => MissionStage::Hold(0),
            MissionStage::Hold(n) if n + 1 >= MISSION_FAILED_HOLD => {
                // `EndPanelHeaderShow(0)`, `EndPanelMissionWordsShow(0)`, la transition `0x800`.
                m.shown = false;
                MissionStage::Closing(0)
            }
            MissionStage::Hold(n) => MissionStage::Hold(n + 1),
            MissionStage::Closing(n) => MissionStage::Closing(n + 1),
            stage => stage,
        };
    }

    /// Le même panneau, A appuyé pendant que son cadre s'ouvre (voir [`MissionPanel::skip`]).
    pub fn skipping(mut self) -> Self {
        if let Some(m) = &mut self.mission {
            m.skip = true;
        }
        self
    }

    /// Le cadre d'une mission ratée est refermé : « TRY AGAIN? » s'ouvre à ce tour.
    pub fn retry_due(&self) -> bool {
        matches!(
            self.mission.map(|m| m.stage),
            Some(MissionStage::Closing(n)) if n >= MISSION_CLOSE_TOURS
        )
    }

    /// Les sons de ce tour (EXP-057) : le jeu change l'état du panneau, et joue son son, un
    /// tour avant que l'écran ne le montre ; un son part donc au tour t si l'affichage change
    /// au tour t + 1 : une rangée (`SE_INPUT`), la mention (`SE_LEVELUP` pour « PERFECT »), un
    /// cran du comptage (`SE_COUNT`) `[CRA][hypothèse vérifiée EXP-057]` (`parfaite` : tours 3,
    /// 13, 24, 35, puis 47 à 67 ; `touchee` : 3, 13, 24, puis 36 à 47).
    pub fn sounds(&self) -> Vec<CommonSound> {
        let next = Panel {
            tours: self.tours + 1,
            ..*self
        };
        let mut sounds = Vec::new();
        if next.rows() > self.rows() {
            sounds.push(CommonSound::Input);
        }
        if next.mention_scale().is_some() && self.mention_scale().is_none() {
            // « Illegal Parts Used » d'abord, sinon « PERFECT » (`0x0200F0C8`).
            sounds.push(if self.results.illegal {
                CommonSound::Useless
            } else {
                CommonSound::LevelUp
            });
        }
        if next.shown_gain() != self.shown_gain() {
            sounds.push(CommonSound::Count);
        }
        // Les deux grands mots d'une mission (`EndPanelMissionWordsShow`).
        if let Some(m) = self.mission
            && m.stage == MissionStage::Opening
            && next.tours == PANEL_ROWS[0]
        {
            sounds.push(m.word_sound());
        }
        sounds
    }

    /// Le compteur d'ouverture du cadre (2 à 10) : le cadre est vu à l'échelle
    /// `ease(compteur, 10)` (voir [`ease`]).
    pub fn opening(&self) -> i32 {
        // Une mission ratée : le cadre se referme, la même courbe à l'envers.
        if let Some(MissionStage::Closing(n)) = self.mission.map(|m| m.stage) {
            return (10 - 2 * n as i32).max(0);
        }
        (2 * (self.tours as i32 + 1)).min(10)
    }

    /// Les lignes affichées (0 à 3 : HP, TIME, COMBO). Le titre et « Cash / Exp » arrivent avec
    /// la première. Une mission n'en a aucune.
    pub fn rows(&self) -> usize {
        if self.mission.is_some() {
            return 0;
        }
        PANEL_ROWS.iter().filter(|&&t| self.tours >= t).count()
    }

    /// La mention (« Illegal Parts Used » d'abord, sinon « PERFECT », `0x0200F0C8`) est-elle
    /// au programme ?
    fn has_mention(&self) -> bool {
        self.mission.is_none() && (self.results.illegal || self.results.perfect)
    }

    /// L'agrandissement de la mention (fx32), `None` si elle n'est pas affichée :
    /// `1 + 0,125 × (1 − ease(c, 10))`, c borné à [0 ; 10] : les images écoulées depuis t = 37,
    /// soit `2 (t − 37)` d'ordinaire `[CRA][vérifiée : relevé 8]` : formule retrouvée
    /// sur les six tailles et places relevées (le départ à 1,125 est lu : `0x0200EC94`,
    /// `data_020AF598` = `0x1200`) ; un tour d'une image de la dérive n'ajoute que 1
    /// `[CRA][CONFIRMÉ EXP-073 : captures de cmd006, 50 045]`.
    pub fn mention_scale(&self) -> Option<i32> {
        if !self.has_mention() || self.tours < PANEL_MENTION {
            return None;
        }
        // Sauté : les images depuis le saut ; sinon depuis t = 37.
        let c = self.mention_counter.clamp(0, 10);
        Some(0x1000 + ((0x200 * (0x1000 - ease(c, 10))) >> 12))
    }

    /// Le tour où le comptage part.
    fn count_start(&self) -> u32 {
        if self.mission.is_some() {
            // Une mission : au 11ᵉ tour des mots (`EndPanelStateMissionShown`).
            PANEL_ROWS[0] + MISSION_COUNT_AFTER
        } else if self.has_mention() {
            PANEL_COUNT_AFTER_MENTION
        } else {
            PANEL_MENTION
        }
    }

    /// Le comptage a-t-il atteint ses deux cibles ? C'est la fin du panneau (son état 14) : A
    /// fait alors sortir de la scène `[CRA][CONFIRMÉ EXP-041, relevé 11]` (victoire parfaite :
    /// état 14 au tour 68 = départ du comptage 47 + 21 points d'expérience). Un A plus tôt
    /// saute le comptage (`0x02010474`) : `[INCONNU]`, pas fait.
    pub fn finished(&self) -> bool {
        if let Some(m) = self.mission {
            return !self.fresh && m.stage == MissionStage::Done;
        }
        !self.fresh
            && self.tours >= self.count_start()
            && self.shown_gain() == (self.results.cash, self.results.exp)
    }

    /// L'argent (centimes) et l'expérience affichés.
    pub fn shown_gain(&self) -> (u32, u32) {
        if self.mission.is_some_and(|m| m.skip) {
            return (self.results.cash, self.results.exp);
        }
        let n = self.tours.saturating_sub(self.count_start());
        (
            (CASH_PER_TOUR * n).min(self.results.cash),
            n.min(self.results.exp),
        )
    }
}

/// Le défilement du logo après `steps` pas (voir [`Finale::lower_scroll`]).
fn scroll_after(steps: u32) -> [u16; 2] {
    let x = LOWER_SCROLL_SPEED * steps as i32;
    [((-x) >> 12) as u16 & 0x1FF, (x >> 12) as u16 & 0x1FF]
}

/// Le panneau « TRY AGAIN? » de la défaite (EXP-041, pas C3d) `[CRA][code lu ; CONFIRMÉ
/// relevé 8]`, tour par tour depuis son départ (`0x02010328`, état 11).
///
/// Image : la même tablette que la victoire, mais avec deux boutons et une main qui pointe le
/// choix ; la croix fait passer la main d'un bouton à l'autre.
///
/// - le cadre s'ouvre comme celui de la victoire ([`Retry::opening`]) ;
/// - au tour 4, les boutons, le texte et le curseur apparaissent (`0x0200F088`) ; « Yes » est
///   choisi (`0x02010288`) ;
/// - ensuite (état 12, `0x0200E388` → `0x0200FF18`), une croix gauche ou droite **nouvellement
///   appuyée** bascule le choix et relance l'animation du curseur ; A valide (B force « No »
///   et valide) : le curseur et le bouton choisi pulsent (`RetryCursorStartEffect`,
///   `RetryButtonStartEffect` : `SpriteObjStartEffect(0x80000)`, de 1,0 à 1,125 en 10 images) ;
///   le curseur garde sa séquence (l'effet rend 2, pas 4), relancée à sa première page quand
///   la pulsation finit (`RetryCursorAnimate`) `[CRA][code lu ; CONFIRMÉ EXP-070 : captures
///   des deux validations du film de la défaite]` ; la pulsation se voit à partir du deuxième
///   pas après la validation `[CRA][vérifiée EXP-070 : les deux validations]` ;
/// - l'horloge du curseur avance de 2 images à chaque tour (dessin, après la lecture des
///   touches) ; quand un tour arrive une image plus tôt (dérive du calendrier), il avance
///   encore de 2, mais le tour suivant n'avance pas : l'animation perd une image à chaque
///   dérive `[CRA][vérifiée : relevé 8]` (mécanisme supposé : intervalles d'affichage
///   comptés par le jeu entre deux tours) ; quand le choix montré change, elle repart de 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Retry {
    /// Tours faits depuis le départ (0 au tour du départ).
    pub tours: u32,
    /// Le choix : « Yes » (rejouer) ou « No ».
    pub yes: bool,
    /// Le choix est validé (son effet : Phase 11).
    pub decided: bool,
    /// Le choix et la validation tels que les sprites du tour les montrent : ceux d'avant la
    /// lecture des touches du tour (les sprites sont préparés avant le gestionnaire de l'état,
    /// `0x0200F760` puis `0x0200E674`) `[CRA][CONFIRMÉ relevé 8]` : un changement de choix se
    /// voit au tour suivant.
    pub drawn: (bool, bool),
    /// L'horloge de l'animation du curseur, en images.
    pub cursor: u32,
    /// Le tour d'avant est arrivé une image plus tôt : ce tour-ci n'avance pas le curseur.
    late: bool,
    /// La pulsation du curseur et du bouton choisi : lancée (`Some(None)`, elle démarre au tour
    /// suivant), puis son temps en images ; l'échelle se lit au dessin.
    pub pulse: Option<Option<i32>>,
    /// La validation de ce tour : la pulsation est lancée au tour suivant.
    pulse_armed: bool,
    /// Après le panneau d'une mission ratée (état 13 au lieu de 12) : `RetryStateWaitChoice`
    /// tourne dès que le cadre est rouvert, au tour même où le jeu montre les boutons (un tour
    /// avant qu'ils ne se voient) : les touches y sont déjà lues `[CRA][code lu ; CONFIRMÉ
    /// EXP-073 : mis_time_no, B lu au tour 3]`.
    pub after_mission: bool,
}

/// La durée d'une pulsation (`SpriteTweenStartScale(1,0 ; 1,125 ; 10)`), en images.
const PULSE_FRAMES: i32 = 10;

/// Le tour (depuis le départ) où les boutons, le texte et le curseur apparaissent.
const RETRY_SHOWN: u32 = 4;

impl Retry {
    /// Le départ (tour 0) : le cadre commence à s'ouvrir.
    pub fn start() -> Self {
        Self {
            tours: 0,
            yes: true,
            decided: false,
            drawn: (true, false),
            cursor: 0,
            late: false,
            pulse: None,
            pulse_armed: false,
            after_mission: false,
        }
    }

    /// Le départ après le panneau d'une mission ratée (voir [`Retry::after_mission`]).
    pub fn start_after_mission() -> Self {
        Self {
            after_mission: true,
            ..Self::start()
        }
    }

    /// Un tour de plus, `elapsed` images après le précédent ; `toggle` : une croix gauche ou
    /// droite vient d'être appuyée ; `decide` : A vient d'être appuyé.
    /// `refuse` : B vient d'être appuyé (`RetryInput`, code `0x7D`) : le choix forcé à « No »
    /// et validé `[CRA][code lu ; CONFIRMÉ EXP-073 : captures de mis_time_no]`.
    pub fn step(&mut self, elapsed: u32, toggle: bool, decide: bool, refuse: bool) {
        self.tours += 1;
        // Les sprites montrent le choix du tour d'avant ; quand il change, l'animation du
        // curseur repart (au tour où le nouveau choix se voit) ; la validation, elle, ne la
        // relance pas.
        let drawn = (self.yes, self.decided);
        if drawn.0 != self.drawn.0 {
            self.cursor = 0;
        }
        self.drawn = drawn;
        // La pulsation (`RetryCursorAnimate`, avant le gestionnaire de l'état) : finie, la
        // séquence du curseur repart.
        self.pulse = match self.pulse {
            Some(None) => Some(Some(0)),
            Some(Some(t)) if t + elapsed as i32 >= PULSE_FRAMES => {
                self.cursor = 0;
                None
            }
            Some(Some(t)) => Some(Some(t + elapsed as i32)),
            None => None,
        };
        if std::mem::take(&mut self.pulse_armed) {
            self.pulse = Some(None);
        }
        // Le jeu montre les boutons un tour avant qu'ils ne se voient (notre `shown`) ; l'état 12
        // lit les touches au tour d'après, celui où ils se voient `[CRA][code lu ; CONFIRMÉ
        // EXP-074 : hadron_lv4, B lu au tour 4]` ; l'état 13, dès le tour où il les montre.
        let listening = if self.after_mission {
            self.tours + 1 >= RETRY_SHOWN
        } else {
            self.tours >= RETRY_SHOWN
        };
        if listening && !self.decided {
            if toggle {
                self.yes = !self.yes;
            }
            if refuse && !decide {
                self.yes = false;
            }
            if decide || refuse {
                self.decided = true;
                self.pulse_armed = true;
            }
        }
        if self.tours >= RETRY_SHOWN && !std::mem::take(&mut self.late) {
            self.cursor += 2;
        }
        if elapsed == 1 {
            self.late = true;
        }
    }

    /// Le compteur d'ouverture du cadre (comme [`Panel::opening`]).
    pub fn opening(&self) -> i32 {
        (2 * (self.tours as i32 + 1)).min(10)
    }

    /// Les boutons, le texte et le curseur sont-ils affichés ?
    pub fn shown(&self) -> bool {
        self.tours >= RETRY_SHOWN
    }
}

/// L'attente du panneau de défaite (`scène + 0x2178`, `+0x217C`, `0x0200DB38` et
/// `0x0200D684`) `[CRA][code lu ; CONFIRMÉ relevé 8]` : au premier pas où la mise en scène voit
/// la pose jouer à moins de 25 images de sa fin (elle la voit telle qu'au pas d'avant : pour
/// `DOWN_M`, une image, au pas qui suit celui où elle part, comme le grand mot), un compteur part
/// de 0 ; il gagne 3 à chaque pas suivant ; quand il dépasse 31, le panneau part au pas d'après
/// (relevé : 13 pas après la fin de la pose).
const RETRY_WAIT_STEP: i32 = 3;
const RETRY_WAIT_END: i32 = 31;
const RETRY_WAIT_POSE: i32 = 25;

/// L'image (comptée depuis celle du verdict) du premier pas de la scène de fin. Entre le
/// verdict et lui, l'écran reste blanc : le jeu charge la scène. Puis il rattrape les tours
/// perdus : trois pas à une image d'intervalle, puis un pas toutes les deux images
/// `[CRA][CONFIRMÉ EXP-041, relevés 6 et 12 ; EXP-071 : les trois fins de end_reward et
/// end_lose, pas relevés]`. Les 82 du relevé 6 d'EXP-041 était la dérive d'un pas (voir
/// [`Finale::frame_with`]) ; le 72 de la défaite, une image trop tôt (les écarts connus des
/// premiers pas après le chargement). La durée du chargement varie un peu d'une arène à
/// l'autre (un retard de la console, que le client n'imite pas).
const VICTORY_FIRST_STEP: u32 = 77;
const DEFEAT_FIRST_STEP: u32 = 73;
/// L'égalité (pose `DRAW_M` sur l'estrade de victoire) `[CRA][CONFIRMÉ EXP-041, relevé 12]`.
const DRAW_FIRST_STEP: u32 = 73;

/// La fin d'un combat d'arcade (`EndSceneMain`, genre 5) `[CRA][code lu]`.
///
/// Image : la scène de fin est la même, mais le bulletin est remplacé par le ticket de score de
/// l'arcade, tenu à part (`crate::arcade_panel::EndPanel`). La scène lui dit seulement quand
/// partir, et quand A a été appuyée ; lui répond quand il a fini.
///
/// En vrai, à chaque tour : `EndSceneStep` (qui pose l'état 5 : le panneau part), puis
/// `ArcadeEndPanelUpdate(panneau, A déjà appuyée)`, puis la lecture de A : la première fois, A
/// est retenue pour toute la scène (elle saute la mise en scène et le compte) ; une fois le
/// panneau fini et l'attente de la pose finie, A lance la sortie.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ArcadeEnd {
    /// Le combat gagné ; nos PV intacts (le panneau part alors après 8 000 ms au lieu de 7 000).
    pub won: bool,
    perfect: bool,
    /// L'état 5 de la scène atteint : le panneau part (`ArcadeEndPanelStart`).
    pub started: bool,
    /// A a été appuyée, une fois pour toutes : donnée au panneau à chaque tour suivant.
    pub skip: bool,
    /// La mise en scène a déjà été sautée.
    scene_skipped: bool,
    /// L'attente de la pose finie (ce que rend `EndSceneStep`), le panneau fini.
    waited: bool,
    panel_done: bool,
    /// A appuyée au dernier pas, pas encore lue par [`Finale::arcade_close`].
    pressed: bool,
}

/// La fin du combat, image par image, du verdict à la scène de fin : le blanc tenu, puis les
/// pas de la scène (caméra et pose) et le retour du blanc.
///
/// Image : après le verdict, le rideau blanc reste baissé le temps de changer le décor ; puis
/// la scène joue, et le rideau remonte d'un cran à chaque pas.
///
/// La luminosité des deux écrans `[CRA][CONFIRMÉ EXP-041]` (relevé 6 : `MASTER_BRIGHT` A et B
/// relevés à la fin de chaque image) : 16 (blanc) jusqu'au premier pas, puis
/// `16 − max(1, n − 1)` une fois n pas faits (15, 15, 14… 1, puis 0 au pas 17). À l'écran,
/// l'image F montre la 3D de l'état de la fin de F − 2 sous la luminosité de la fin de F − 1
/// (`tests/end_timeline.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Finale {
    pub camera: EndCamera,
    pub pose: EndPose,
    /// Images passées depuis celle du verdict.
    pub frame: u32,
    /// Pas de la scène déjà faits.
    pub steps: u32,
    /// L'image du premier pas imposée (un juge : la durée du chargement que le relevé a
    /// mesurée, variable d'une arène à l'autre, non imitée) ; `None` : le calendrier.
    pub first_step: Option<u32>,
    /// Le fondu du grand mot, lancé au pas qui suit la fin de la pose (voir [`Finale::frame`]).
    pub word: Option<WordFade>,
    /// Le fondu tel que les registres le montrent : celui du pas d'avant. `0x0203C820` ne fait
    /// que ranger les poids en attente (`data_020C8410`, code 2) ; ils arrivent dans
    /// `BLDCNT` / `BLDALPHA` au tour suivant `[CRA][code lu ; CONFIRMÉ EXP-041, relevé 6]`.
    shown_word: Option<WordFade>,
    /// L'image (depuis le verdict) du dernier pas.
    last_step: u32,
    /// Pour suivre un relevé : les images écoulées comptées par le jeu pour le fondu du grand
    /// mot (voir [`Finale::frame_at_tour`]), au lieu de celles depuis le dernier pas.
    tour_elapsed: Option<u32>,
    /// La longueur de la pose de fin (images de son animation).
    length: u16,
    /// Le panneau des résultats, une fois parti.
    pub panel: Option<Panel>,
    /// Ce que le panneau affichera, une fois parti (voir [`Finale::open_panel`]).
    panel_due: Option<Results>,
    /// Le panneau « TRY AGAIN? » de la défaite, une fois parti.
    pub retry: Option<Retry>,
    /// L'attente de ce panneau (voir [`RETRY_WAIT_STEP`]) : le compteur, une fois parti.
    retry_wait: Option<i32>,
    /// Les touches reçues depuis le dernier pas (croix gauche ou droite, A), lues au pas
    /// suivant comme des touches « nouvellement appuyées ».
    pending: (bool, bool),
    /// B reçu depuis le dernier pas (voir [`Finale::refuse`]).
    refuse_pending: bool,
    /// Celles de la seule lecture de la manette du blanc ([`BLANK_PAD_READ`]), rendues au
    /// premier pas.
    blank_pad: (bool, bool),
    /// A reçu pour le saut, appliqué au pas suivant ; le panneau sauté paraît un pas plus tard
    /// encore `[CRA][CONFIRMÉ EXP-071 : captures de la récompense]`.
    skip_due: bool,
    skipped_panel_due: bool,
    /// Le saut s'est appliqué au dernier pas (le grand mot et le panneau final mis en file au
    /// même tour : leurs copies vers la mémoire vidéo prennent du budget du tour).
    pub skipped_now: bool,
    /// La sortie (`scène + 0x2134`, état 10 de `0x0200C820`) : 0 au pas qui suit le choix,
    /// puis −1 par pas jusqu'à −17 ; la luminosité des deux écrans suit vers le noir (voir
    /// [`Finale::master_bright`]). Ensuite, le jeu quitte la scène (menus ou aventure :
    /// Phases 11 et 12).
    pub exit: Option<i32>,
    /// Le choix est fait (le panneau passe à son état 14) ; la scène le voit au pas suivant et
    /// entre en sortie `[CRA][CONFIRMÉ EXP-041, relevés 8 et 11]` (A à l'image 6259, état 14
    /// du panneau vu à 6262, −1 à 6263).
    exit_due: bool,
    /// Une égalité : le rail et la caméra de la victoire, mais « TRY AGAIN? » comme une
    /// défaite (le panneau passe aux états 11 et 12) et son propre calendrier
    /// `[CRA][CONFIRMÉ EXP-041, relevés 11 et 12]`.
    pub draw: bool,
    /// Une mission (genre 6 de la scène de fin), réussie ou non : son panneau à deux grands
    /// mots au lieu du bulletin de la victoire ou de « TRY AGAIN? » (voir [`MissionPanel`]).
    pub mission: Option<bool>,
    /// La reprise interdite (`EndPanel + 0x1C` nul : le genre 2 de la scène de fin, la survie) :
    /// une défaite n'ouvre pas « TRY AGAIN? » ; le panneau passe à son état 14, qui attend A
    /// (`EndPanelStateWaitA`) `[CRA][code lu ; CONFIRMÉ EXP-073 : surv_lost]`.
    pub no_retry: bool,
    /// Un combat d'arcade (genre 5 de la scène de fin) : son panneau de score à la place du
    /// bulletin et de « TRY AGAIN? » (voir [`ArcadeEnd`]).
    pub arcade: Option<ArcadeEnd>,
    /// Les images comptées par le dernier pas (`FramesSinceLastTick`) : le panneau de l'arcade
    /// avance ses effets d'autant (`BgEffectStepBoth(−1)`).
    pub last_elapsed: i32,
    /// Le moment de la préparation imposé (un juge : il suit le chargement de la console, voir
    /// [`prepared_after_arcade_panel`]) ; `None` : celui du calendrier (`PREPARED_AT`).
    pub prepared_at: Option<u64>,
    /// La musique du résultat (voir [`Finale::with_music`]) ; `None` : aucune demandée.
    pub music: Option<EndMusic>,
    /// Les sons demandés pendant la dernière image (EXP-057) : la musique, le panneau.
    pub sounds: StepSounds<SoundRequest>,
}

/// Les images (depuis le verdict) de la musique de la fin `[CRA][hypothèse vérifiée EXP-057]`
/// (les trois scènes de `end_film_son.log`, `stage001`, `SP_07` ; le chargement de la scène
/// pourrait les décaler ailleurs) : la musique d'avant le combat revient (`SoundBgmStatePop`),
/// `EndSceneMain` la coupe, puis lance celle du résultat.
const MUSIC_RESUME_AT: u32 = 12;
const MUSIC_STOP_AT: u32 = 24;
const MUSIC_RESULT_AT: u32 = 64;

/// L'image (depuis la fin du tour du verdict) de la seule lecture de la manette avant le
/// premier pas : au retour de `BattleFlowLoop`, `RandSeed(ReadTickCounter())` (verdict + 26),
/// puis la fin d'image suivante lit la manette (`ReadPad`, verdict + 28) ; le chargement de la
/// scène fige ensuite tout. Le premier tour de la scène teste les touches nouvellement appuyées
/// (`g_pad + 2`) **avant** sa propre lecture (`EndSceneMain`) : il voit celles de cette lecture
/// `[CRA][code lu ; hypothèse vérifiée EXP-073 : rand_calls.lua, cmd001 (A appuyée à + 28 :
/// le saut), cmd002, cmd004 (A appuyée à + 29 : pas de saut)]`.
pub const BLANK_PAD_READ: u32 = 27;

/// La valeur où s'arrête la sortie (`0x0200D3DC` : la sortie continue tant qu'elle n'est pas
/// sous −16).
const EXIT_DARKEST: i32 = -17;

impl Finale {
    /// La fin qui commence au verdict, avec la caméra de fin `camera` (rail à l'image 0) et une
    /// pose de `length` images.
    pub fn new(camera: EndCamera, length: u16) -> Self {
        Self {
            camera,
            pose: EndPose::default(),
            frame: 0,
            steps: 0,
            word: None,
            shown_word: None,
            last_step: 0,
            tour_elapsed: None,
            first_step: None,
            length,
            panel: None,
            panel_due: None,
            retry: None,
            retry_wait: None,
            pending: (false, false),
            refuse_pending: false,
            blank_pad: (false, false),
            skip_due: false,
            skipped_panel_due: false,
            skipped_now: false,
            exit: None,
            exit_due: false,
            draw: false,
            mission: None,
            no_retry: false,
            arcade: None,
            last_elapsed: 0,
            prepared_at: None,
            music: None,
            sounds: StepSounds::default(),
        }
    }

    /// La même fin, pour une mission (réussie ou non), qui affichera `results` : la prime de
    /// la mission, ou rien.
    pub fn for_mission(mut self, won: bool, results: Results) -> Self {
        self.mission = Some(won);
        self.panel_due = Some(results);
        self
    }

    /// La même fin, sans reprise (voir [`Finale::no_retry`]).
    pub fn without_retry(mut self) -> Self {
        self.no_retry = true;
        self
    }

    /// La même fin, pour un combat d'arcade : `won` gagné, `perfect` nos PV intacts.
    pub fn for_arcade(mut self, won: bool, perfect: bool) -> Self {
        self.arcade = Some(ArcadeEnd {
            won,
            perfect,
            ..ArcadeEnd::default()
        });
        self
    }

    /// La fin du tour d'un combat d'arcade, après le panneau (`done` : il a fini) : A, appuyée
    /// à ce pas, est retenue pour les tours suivants ; le panneau fini et l'attente de la pose
    /// finie, elle lance la sortie (le son 7, puis le noir dès le pas suivant) `[CRA][code lu]`.
    pub fn arcade_close(&mut self, done: bool) {
        let Some(a) = &mut self.arcade else {
            return;
        };
        a.panel_done |= done;
        if !std::mem::take(&mut a.pressed) {
            return;
        }
        a.skip = true;
        // (Comme le choix de « TRY AGAIN? » : la sortie part au pas suivant, le premier cran de
        // noir au pas d'après `[CRA][CONFIRMÉ EXP-073 : captures du fondu d'arcade_lost]`.)
        if a.panel_done && a.waited && self.exit.is_none() && !self.exit_due {
            self.exit_due = true;
            self.sounds.push(SoundRequest::Screen(7));
        }
    }

    /// Le panneau qui part : celui d'une mission, sinon le bulletin de la victoire.
    fn new_panel(&self, results: Results, skipped: bool, elapsed: i32) -> Panel {
        match (self.mission, skipped) {
            (Some(won), false) => Panel::start_mission(results, won),
            // Une mission ratée sautée par A : `EndSceneStep` met fin à l'attente de la défaite
            // (`defeat_wait` = 2) et `EndPanelStart` part au même tour ; le cadre s'ouvre, et
            // `EndPanelSkip`, qui le trouve parti, ne fait que retenir le saut
            // `[CRA][code lu ; CONFIRMÉ EXP-073 : captures de mis_time_lost]`.
            (Some(false), true) => Panel::start_mission(results, false).skipping(),
            (Some(true), true) => Panel::skipped_mission(results, true, elapsed),
            (None, false) => Panel::start(results),
            (None, true) => Panel::skipped(results),
        }
    }

    /// La même fin, avec la musique du résultat `music`.
    pub fn with_music(mut self, music: EndMusic) -> Self {
        self.music = Some(music);
        self
    }

    /// La même fin, pour une égalité (voir [`Finale::draw`]).
    pub fn for_draw(mut self) -> Self {
        self.draw = true;
        self
    }

    /// Une croix gauche ou droite (`toggle`) ou A (`decide`) vient d'être appuyée : le panneau
    /// « TRY AGAIN? » la lira au prochain pas.
    pub fn press(&mut self, toggle: bool, decide: bool) {
        self.pending.0 |= toggle;
        self.pending.1 |= decide;
    }

    /// B vient d'être appuyé : le panneau « TRY AGAIN? » le lira au prochain pas (il force
    /// « No »).
    pub fn refuse(&mut self) {
        self.refuse_pending = true;
    }

    /// Le panneau des résultats d'une victoire partira sur l'horloge (voir [`panel_due`]) et
    /// affichera `results`.
    pub fn open_panel(&mut self, results: Results) {
        self.panel_due = Some(results);
    }

    /// L'image (depuis le verdict) où tombe le pas n° `n` (compté depuis 1).
    fn due(&self, n: u32) -> u32 {
        let first = if let Some(first) = self.first_step {
            first
        } else if self.draw {
            DRAW_FIRST_STEP
        } else if self.camera.defeat {
            DEFEAT_FIRST_STEP
        } else {
            VICTORY_FIRST_STEP
        };
        let k = n.saturating_sub(1);
        first + if k <= 2 { k } else { 2 * k - 2 }
    }

    /// Une image de plus : rend `true` si un pas de la scène y est tombé. Un pas, dans l'ordre
    /// de la mise en scène (`0x0200D684`) `[CRA][code lu]` : si la pose était arrivée au bout
    /// au pas d'avant, le grand mot commence (`0x0200DB38` → `0x0200DD54`) ; la caméra sur le
    /// rail `rail` ; la pose (pendant le dessin du Robo) ; le fondu du mot (`0x02060104`), des
    /// images écoulées depuis le pas d'avant.
    pub fn frame(&mut self, rail: &IntroPath) -> bool {
        let step = self.frame + 1 >= self.due(self.steps + 1);
        self.frame_with(rail, step)
    }

    /// Comme [`Finale::frame`], le pas fait par les tours d'un relevé (un juge) : à la dernière
    /// image de chaque tour (`tour_end`), dès le premier pas ([`Finale::first_step`]). Le jeu
    /// fait un pas par tour ; ses tours d'une image (le rattrapage après le chargement, la
    /// dérive de l'horloge de la console) ne sont pas imités par le calendrier du client
    /// `[CRA][CONFIRMÉ EXP-073 : MASTER_BRIGHT relevé image par image, cmd001]`.
    ///
    /// `elapsed` : les images que le jeu compte pour le fondu du grand mot, si elles diffèrent
    /// de celles depuis le dernier pas : autour d'un tour d'une image de la dérive, le jeu
    /// compte 2 puis 1 au lieu de 1 puis 2 `[CRA][CONFIRMÉ EXP-073 : captures de cmd002 et
    /// cmd006]`.
    pub fn frame_at_tour(
        &mut self,
        rail: &IntroPath,
        tour_end: bool,
        elapsed: Option<u32>,
    ) -> bool {
        let step = tour_end && self.frame + 1 >= self.due(1);
        self.tour_elapsed = elapsed;
        self.frame_with(rail, step)
    }

    /// Hors des genres 1 et 6 de la scène de fin (ici le genre 2, la survie), le chef de la scène
    /// joue lui aussi le son du choix quand A lance la sortie (`EndSceneMain`, `0x0200D1CC`), à
    /// la même image que le panneau `[CRA][code lu ; CONFIRMÉ EXP-073 : le son des trois
    /// victoires de surv_win ; la défaite : code lu]`.
    fn say_scene_choice(&mut self) {
        if self.no_retry {
            self.sounds.push(SoundRequest::Common(CommonSound::DecideB));
        }
    }

    /// Comme [`Finale::frame`], le pas imposé (`step`) au lieu du calendrier : pour suivre un
    /// relevé. Le calendrier dérive en effet d'une image de temps en temps : dans le jeu, un pas
    /// arrive une image plus tôt toutes les 160 à 190 images environ, aux mêmes images
    /// absolues dans les deux scènes du relevé 6 (5156, 5171, 5506, 5693…) : le tour de boucle
    /// suit l'horloge de la console, pas le compte des pas `[INCONNU]` (règle à lire ; sans
    /// effet visible dans la fenêtre, qui montre une image sur deux).
    pub fn frame_with(&mut self, rail: &IntroPath, step: bool) -> bool {
        self.frame += 1;
        self.sounds = StepSounds::default();
        match self.frame {
            MUSIC_RESUME_AT => self.sounds.push(SoundRequest::Music(Music::ResumeAfterKo)),
            MUSIC_STOP_AT => self
                .sounds
                .push(SoundRequest::Music(Music::Stop { fade: 0 })),
            MUSIC_RESULT_AT => {
                if let Some(music) = self.music {
                    self.sounds.push(SoundRequest::Music(Music::Result(music)));
                }
            }
            _ => {}
        }
        // Le blanc d'avant le premier pas : le jeu n'y lit la manette qu'une fois.
        if self.steps == 0 {
            if self.frame == BLANK_PAD_READ {
                self.blank_pad = self.pending;
            }
            self.pending = if step { self.blank_pad } else { (false, false) };
            self.refuse_pending = false;
        }
        if !step {
            return false;
        }
        self.steps += 1;
        // Les poids rangés au pas d'avant arrivent dans les registres.
        self.shown_word = self.word;
        // A reçu depuis le pas d'avant (`EndSceneStep`, son troisième argument) : la caméra à
        // sa place finale, la pose sur sa dernière image, le grand mot relancé
        // (`EndWordStart`) ; le panneau, plus bas, paraît dans son état final
        // `[CRA][code lu ; CONFIRMÉ EXP-071]`. La défaite et l'égalité sautées : l'attente de la
        // pose finie d'un coup, puis « TRY AGAIN? », ou l'état 14 sans reprise `[CRA][code lu ;
        // CONFIRMÉ EXP-074 : hadron18, cmd099 et cmd118]`.
        // (Une mission ratée se saute aussi : son panneau est celui du genre 6.)
        let skip = std::mem::replace(&mut self.skip_due, self.pending.1)
            && self.panel.is_none()
            && self.retry.is_none()
            && self.arcade.is_none_or(|a| !a.scene_skipped);
        self.skipped_now = skip;
        if skip {
            // (L'arcade : le saut vaut une fois, et finit aussi l'attente de la pose,
            // `defeat_wait` = 2.)
            if let Some(a) = &mut self.arcade {
                a.scene_skipped = true;
                self.retry_wait = Some(RETRY_WAIT_END + 1);
            }
            // (Une défaite sautée : sans reprise, le panneau à son état 14 (`EndPanelSkip`) ;
            // avec reprise, « TRY AGAIN? » au pas suivant : l'attente finie au prochain pas,
            // `RETRY_WAIT_END` + 3 `[CRA][CONFIRMÉ M6-c0 : hadron18 cmd118, air_fusion, l'ouverture
            // du cadre au pas d'après le saut]`.)
            if (self.no_retry || self.mission.is_none()) && (self.camera.defeat || self.draw) {
                self.retry_wait = Some(if self.no_retry {
                    RETRY_WAIT_END + 1
                } else {
                    RETRY_WAIT_END
                });
            }
            self.camera.stage = Stage::Still;
            let end = Fx32::from_raw(i32::from(self.length) << 12);
            self.pose.playing = true;
            self.pose.clock = end - Fx32::from_raw(1);
            self.pose.ended = true;
            // (`EndWordStart` ne relance pas un mot déjà parti `[CRA][CONFIRMÉ EXP-073 :
            // captures d'une mission gagnée, A appuyé le mot déjà affiché]`.)
            if self.word.is_none() {
                self.word = Some(WordFade::start());
            }
        }
        if self.word.is_none() && self.pose.ended {
            self.word = Some(WordFade::start());
        }
        self.camera.step(rail);
        // La pose telle que la mise en scène la voit : avant que le dessin du Robo ne la fasse
        // avancer (comme le départ du grand mot).
        let before = self.pose;
        self.pose.step(&self.camera, self.length);
        let elapsed = self
            .tour_elapsed
            .take()
            .unwrap_or(self.frame - self.last_step) as i32;
        self.last_elapsed = elapsed;
        if let Some(word) = &mut self.word {
            word.step(elapsed);
        }
        // Le panneau, après la mise en scène (`0x0200C820` : départ quand l'état vaut 5, puis
        // mise à jour à chaque tour).
        match (&mut self.panel, self.panel_due) {
            (Some(panel), _) => panel.step(elapsed),
            (None, Some(results)) if std::mem::replace(&mut self.skipped_panel_due, skip) => {
                // `EndPanelShowFinalState` → `EndPanelMentionTryShow` : la mention paraît
                // aussitôt, avec son son `[CRA][code lu ; CONFIRMÉ EXP-073 : relevé du son du
                // jour 1, images 26 813 et 50 034]`.
                let panel = self.new_panel(results, true, elapsed);
                if panel.has_mention() {
                    self.sounds.push(SoundRequest::Common(if results.illegal {
                        CommonSound::Useless
                    } else {
                        CommonSound::LevelUp
                    }));
                }
                // `EndPanelMissionWordsShow` : le son des deux mots, lancés aussitôt (une mission
                // ratée : à l'ouverture du cadre, voir `Panel::sounds`).
                if let Some(m) = panel.mission.filter(|m| m.shown) {
                    self.sounds.push(SoundRequest::Common(m.word_sound()));
                }
                self.panel = Some(panel);
                self.panel_due = None;
            }
            // (Une mission ratée : son panneau part à la place de « TRY AGAIN? », plus bas.)
            (None, Some(results))
                if self.mission != Some(false) && panel_due(self.frame, results.perfect) =>
            {
                self.panel = Some(self.new_panel(results, false, elapsed));
                self.panel_due = None;
            }
            _ => {}
        }
        if let Some(panel) = &self.panel {
            for sound in panel.sounds() {
                self.sounds.push(SoundRequest::Common(sound));
            }
        }
        // La sortie : un cran de plus vers le noir (`0x0200D3CC`), ou son départ si le choix a
        // été fait au pas d'avant.
        match &mut self.exit {
            Some(v) if *v > EXIT_DARKEST => *v -= 1,
            Some(_) => {}
            None if std::mem::take(&mut self.exit_due) => self.exit = Some(0),
            None => {}
        }
        // La défaite et l'égalité : l'attente, puis « TRY AGAIN? ».
        let (toggle, decide) = std::mem::take(&mut self.pending);
        let refuse = std::mem::take(&mut self.refuse_pending);
        // La victoire : A sur le panneau fini lance la sortie.
        if decide && self.exit.is_none() && self.panel.is_some_and(|p| p.finished()) {
            self.exit_due = true;
            // Le choix entendu (`0x0200E374`).
            self.sounds.push(SoundRequest::Common(CommonSound::DecideB));
            self.say_scene_choice();
        }
        if self.camera.defeat || self.draw || self.arcade.is_some() {
            match (&mut self.retry, self.retry_wait) {
                // L'arcade : ni « TRY AGAIN? » ni panneau de mission ; l'attente finie est
                // seulement notée (elle compte aussi après une victoire).
                (None, Some(wait)) if wait > RETRY_WAIT_END && self.arcade.is_some() => {
                    if let Some(a) = &mut self.arcade {
                        a.waited = true;
                    }
                }
                (Some(retry), _) => {
                    retry.step(elapsed as u32, toggle, decide, refuse);
                    // Le choix validé (« Yes » comme « No ») lance la sortie.
                    if retry.decided && self.exit.is_none() {
                        self.exit_due = true;
                    }
                }
                // Une mission ratée (`EndPanelStart`, genre 6) : le panneau aux deux mots part à
                // la place de « TRY AGAIN? », qui ne s'ouvre qu'une fois son cadre refermé.
                (None, Some(wait)) if wait > RETRY_WAIT_END && self.mission.is_some() => {
                    if let Some(results) = self.panel_due.take() {
                        self.panel = Some(self.new_panel(results, false, elapsed));
                    } else if self.panel.is_some_and(|p| p.retry_due()) {
                        self.panel = None;
                        self.retry = Some(Retry::start_after_mission());
                    }
                }
                // Sans reprise (`EndPanelStart` : l'état 14) : A lance la sortie.
                (None, Some(wait)) if wait > RETRY_WAIT_END && self.no_retry => {
                    if decide && self.exit.is_none() && !self.exit_due {
                        self.exit_due = true;
                        self.sounds.push(SoundRequest::Common(CommonSound::DecideB));
                        self.say_scene_choice();
                    }
                }
                (None, Some(wait)) if wait > RETRY_WAIT_END => {
                    self.retry = Some(Retry::start());
                }
                (None, Some(wait)) => self.retry_wait = Some(wait + RETRY_WAIT_STEP),
                (None, None) => {
                    let left = i32::from(self.length) * 0x1000 - before.clock.raw();
                    if before.playing && left < RETRY_WAIT_POSE << 12 {
                        // Le compteur gagne 3 dès ce tour (`EndSceneStep`). « TRY AGAIN? » part
                        // ici un tour plus tard : il montre tout de suite ce que le jeu ne
                        // montre qu'au tour suivant ; le panneau de l'arcade tient ce retard à
                        // l'affichage.
                        self.retry_wait = Some(if self.arcade.is_some() {
                            RETRY_WAIT_STEP
                        } else {
                            0
                        });
                    }
                }
            }
        }
        // L'arcade : A de ce pas, gardée pour `arcade_close` ; l'état 5 de la scène (le panneau
        // part) : une victoire sur l'horloge, comme le bulletin (`perfect` 1 ou 0) ; sinon
        // (`perfect` 2) quand l'attente de la pose est finie.
        if let Some(a) = &mut self.arcade {
            a.pressed = decide;
            if !a.started {
                a.started = if a.won {
                    let prepared = self.prepared_at.unwrap_or(PREPARED_AT - 2 * FRAME_CYCLES);
                    panel_due_since(self.frame, a.perfect, prepared)
                } else {
                    a.waited
                };
            }
        }
        self.last_step = self.frame;
        true
    }

    /// `BLDCNT` de l'écran du haut à la fin de l'image : 0, puis `0x0340` une fois le grand mot
    /// lancé `[CRA][CONFIRMÉ EXP-041]` (relevé 6).
    pub fn bldcnt(&self) -> u16 {
        if self.shown_word.is_some() { 0x0340 } else { 0 }
    }

    /// `BLDALPHA` de l'écran du haut à la fin de l'image, une fois le grand mot lancé (sans
    /// effet avant : `BLDCNT` = 0).
    pub fn bldalpha(&self) -> u16 {
        self.shown_word.map_or(0, |w| w.bldalpha())
    }

    /// Les octets déjà en attente de copie vers la mémoire vidéo au tour d'un saut : le grand
    /// mot (`BigWordQueueGfx` : 0x2000 + 0x20), puis ce qu'ajoute `EndPanelSkip` selon le genre
    /// de la fin : l'écran du panneau (`EndPanelQueuePalette`, 0x400 : la victoire et son
    /// bulletin, « TRY AGAIN? », une mission) et les textes du bulletin (2 × 0x380) ; rien
    /// sans reprise (état 0xE) ni à l'arcade (genre 5) `[CRA][code lu ; CONFIRMÉ EXP-073 :
    /// vram_copies.lua, cmd001 (0x2B20) ; CONFIRMÉ M6-c0 : cmd118 (0x2420 et les 8 octets de
    /// chaque tour), cmd099 (0x2020)]`.
    pub fn skip_copies(&self) -> usize {
        const WORD: usize = 0x2020;
        if self.panel_due.is_some() {
            WORD + 0x400 + 0x700
        } else if self.no_retry || self.arcade.is_some() {
            WORD
        } else {
            WORD + 0x400
        }
    }

    /// Le grand mot est-il à l'écran (ses sprites posés, même à poids nul) ?
    pub fn word_shown(&self) -> bool {
        self.shown_word.is_some()
    }

    /// Le défilement du fond de l'écran du bas (le logo, BG0 du moteur B), `[BG0HOFS,
    /// BG0VOFS]` sur 9 bits : en diagonale, 0,375 pixel par pas de la scène, la partie entière
    /// vers le bas (`⌊−0,375 × m⌋`, `⌊0,375 × m⌋` après m pas) `[CRA][CONFIRMÉ EXP-041]`
    /// (relevé 7, `end_bottom.lua` : toutes les écritures faites pendant la scène sauf la
    /// première, dans les deux scènes, dérives du calendrier comprises : le logo avance par pas,
    /// pas par image). Écrit par l'objet fond
    /// (`0x0205E784`, cas 4 → `0x0203C3D4`), appliqué au retour de l'affichage ; qui règle la
    /// vitesse : `[INCONNU]`.
    pub fn lower_scroll(&self) -> [u16; 2] {
        scroll_after(self.steps)
    }

    /// Le défilement du logo tel que l'écran le montre : celui du pas d'avant. Comme les poids
    /// du grand mot, la valeur calculée à un pas est rangée en attente et n'arrive dans les
    /// registres affichés qu'au tour suivant (EXP-041, pas C3b-1 : seule règle qui colle aussi
    /// aux pas d'affilée, là où « l'état de trois images plus tôt » du pas C2 se trompe ;
    /// relevé 8, victoire touchée, images 4970, 5157, 5172).
    pub fn shown_lower_scroll(&self) -> [u16; 2] {
        scroll_after(self.steps.saturating_sub(1))
    }

    /// La scène a-t-elle commencé (au moins un pas) ?
    pub fn started(&self) -> bool {
        self.steps > 0
    }

    /// `MASTER_BRIGHT` des deux écrans à la fin de l'image : vers le blanc à l'arrivée
    /// ([`Finale::whiteness`], `0x4000 | n`), vers le noir à la sortie (`0x8000 | k`, k = −
    /// [`Finale::exit`], jusqu'à 17 : la puce plafonne à 16) `[CRA][CONFIRMÉ EXP-041, relevé
    /// 11]` (écritures guettées : `0x8001` à `0x8011` sur les deux écrans, un cran par tour).
    pub fn master_bright(&self) -> u16 {
        match self.exit {
            Some(v) if v < 0 => 0x8000 | (v.unsigned_abs() as u16 & 0x1F),
            _ => match self.whiteness() {
                0 => 0,
                w => 0x4000 | w,
            },
        }
    }

    /// La luminosité des deux écrans à la fin de l'image, vers le blanc, de 0 à 16 (voir
    /// [`Finale`]).
    pub fn whiteness(&self) -> u16 {
        match self.steps {
            0 => 16,
            n => 16u16.saturating_sub(n.saturating_sub(1).clamp(1, 16) as u16),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les images des pas : trois d'affilée après le chargement, puis un toutes les deux
    /// images (relevé 6 d'EXP-041, sans la dérive de son 82 ; les trois fins d'EXP-071) :
    /// victoire 77, 78, 79, 81, 83… ; défaite 73, 74, 75, 77, 79…
    #[test]
    fn the_finale_steps_fall_on_the_game_frames() {
        let framing = Framing::of(Fx32::from_raw(52_429));
        for (defeat, expected) in [
            (false, [77, 78, 79, 81, 83, 85, 87]),
            (true, [73, 74, 75, 77, 79, 81, 83]),
        ] {
            let finale = Finale::new(EndCamera::new(defeat, Vec3::ZERO, framing), 1);
            let got: Vec<u32> = (1..=7).map(|n| finale.due(n)).collect();
            assert_eq!(got, expected);
        }
    }

    #[test]
    fn the_white_lifts_one_notch_per_step() {
        let framing = Framing::of(Fx32::from_raw(52_429));
        let mut finale = Finale::new(EndCamera::new(false, Vec3::ZERO, framing), 1);
        assert_eq!(finale.whiteness(), 16);
        for (steps, white) in [(1, 15), (2, 15), (3, 14), (16, 1), (17, 0), (40, 0)] {
            finale.steps = steps;
            assert_eq!(finale.whiteness(), white);
        }
    }

    /// Le panneau de la victoire parfaite du relevé 8 : lignes aux tours 4, 14, 25, mention à
    /// 36 (1,125 jusqu'au tour 37, 1,0 au tour 42), comptage de 48 à 68.
    #[test]
    fn the_panel_unfolds_like_the_probe() {
        let results = Results {
            hp_rank: 0,
            time_rank: 0,
            combo: 0,
            perfect: true,
            illegal: false,
            cash: 650,
            exp: 21,
        };
        let mut panel = Panel::start(results);
        let mut seen = Vec::new();
        for _ in 0..80 {
            seen.push((
                panel.opening(),
                panel.rows(),
                panel.mention_scale(),
                panel.shown_gain(),
            ));
            panel.step(2);
        }
        assert_eq!(seen[0].0, 2);
        assert_eq!(seen[4].0, 10);
        assert_eq!((seen[3].1, seen[4].1, seen[14].1, seen[25].1), (0, 1, 2, 3));
        assert_eq!(
            (seen[35].2, seen[36].2, seen[37].2),
            (None, Some(0x1200), Some(0x1200))
        );
        assert_eq!(seen[42].2, Some(0x1000));
        assert_eq!((seen[47].3, seen[48].3), ((0, 0), (40, 1)));
        // L'argent atteint sa cible au 17ᵉ cran (680, bloqué à 650), l'expérience au 21ᵉ.
        assert_eq!((seen[63].3, seen[64].3), ((640, 16), (650, 17)));
        assert_eq!((seen[67].3, seen[68].3), ((650, 20), (650, 21)));
    }

    /// Le départ du panneau sur l'horloge : relevé 8, verdict + 540 avec « PERFECT » (pas
    /// précédent à + 538), + 480 sans (pas précédent à + 478).
    #[test]
    fn the_panel_starts_on_the_console_clock() {
        assert!(!panel_due(538, true));
        assert!(panel_due(540, true));
        assert!(!panel_due(478, false));
        assert!(panel_due(480, false));
    }

    /// `SP_07` : taille 12,8 (52 429) → distance 107 828 et hauteur visée 26 214, relevées.
    #[test]
    fn framing_of_sp07_matches_the_probe() {
        let f = Framing::of(Fx32::from_raw(52_429));
        assert_eq!((f.distance.raw(), f.aim_height.raw()), (107_828, 26_214));
    }
}
