//! La scène d'un PNJ : les commandes du script de l'aventure que le directeur sait jouer, et la
//! machine à écrire des répliques (EXP-070, EXP-071 ; fiche `docs/re/systems/adventure-script.md`)
//! `[CRA][code lu]`.
//!
//! Image : le lecteur ([`super::vm`]) tend au directeur une note qui agit ; le directeur
//! ([`super::director`]) la traduit en [`Op`], opérandes résolus (le personnage de la carte, le
//! texte de la réplique…), puis la joue sur un ou plusieurs tours ([`super::Field`]).

use super::keys;

/// Vers qui se tourne un personnage (`AdvScriptCmdActorFace`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toward {
    /// Vers un autre personnage (`AdvActorFacingToward`).
    Actor(usize),
    /// Une orientation (0 bas, 1 gauche, 2 droite, 3 haut).
    Facing(i32),
}

/// Une commande du script, opérandes résolus ; les personnages sont des numéros du tableau de
/// la carte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    /// `ActorSpawn` (0x10) : le n° du script reçoit un personnage (le rang suivant s'il n'en a
    /// pas), préparé d'après la fiche `perform/actor` de son nom ; les séquences de son chibi
    /// (`+0x1DC`) gagnent le masque (EXP-072).
    Spawn { n: u8, name: String, mask: u32 },
    /// `SetPlayerActor` (0x13) : le personnage joué (`D + 0x2D0`).
    SetPlayer { actor: usize },
    /// `CameraFocus` (0x0B) : la caméra suit un personnage, ou plus personne (EXP-072), ou se
    /// pose sur une case (`cell`, le centre en `fx32`).
    CameraFocus {
        actor: Option<usize>,
        cell: Option<(i32, i32)>,
    },
    /// `CameraPanAddPoint` (0x0C) : un point au parcours (le personnage, une case, ou le dernier
    /// point : `last`), la vitesse (`fx32` par tour).
    PanPoint {
        actor: Option<usize>,
        cell: Option<(i32, i32)>,
        last: bool,
        speed: i32,
    },
    /// `WindowRect` (0x3D) : le rectangle de fenêtre vers les bords lus dans les variables
    /// `vars` (gauche, haut, droite, bas), en cases depuis le coin de la vue (`cells`) ou en
    /// pixels, en `tours` tours ; `wait` : attendre la fin.
    WindowRect {
        vars: [i32; 4],
        cells: bool,
        tours: i32,
        wait: bool,
    },
    /// `SetDay` (0x07) : le jour (0 : le suivant) ; la scène se recharge (état 0x1B).
    SetDay { day: i32 },
    /// `ChangeMap` (0x08) : la carte nommée, chargée après la sortie en fondu (état 0x19).
    ChangeMap { name: String },
    /// `PlayMovie` (0x2B) : le film n° `n` (0 à 7 : l'état du jeu 0xD + n).
    PlayMovie { n: u8 },
    /// `ShopOpen` (0x32) : la boutique du genre `genre` (1 objets, sinon pièces), fiche `name`
    /// (`perform/shop`) : l'état du jeu 6.
    ShopOpen { genre: u8, name: String },
    /// `BrushBattle` (0x3A) : le concours de nettoyage (l'état du jeu `0x2E`).
    BrushBattle(super::BrushRequest),
    /// `ArcadeRun` (0x35) : l'arcade (l'état du jeu `0xC`), son résultat dans la variable `var`.
    ArcadeRun { var: i32 },
    /// `SurvivalBattle` (0x43) : la survie (l'état du jeu `0x30`).
    SurvivalBattle(super::SurviveRequest),
    /// `StartRequest11` (0x42) : le combat libre de la borne (l'état du jeu `0x2F`).
    KioskBattle,
    /// `CameraPanPause` (0x0D) : un point au même endroit, la pause (tours).
    PanPause { pause: i32 },
    /// `CameraPanRun` (0x0E) : le parcours lancé ; `wait` : la commande attend sa fin.
    PanRun { wait: bool },
    /// `ActorWarp` (0x14) de genre « arrivée » : à l'approche du passage franchi (EXP-072).
    WarpArrival { actor: usize },
    /// `MapCellObjSet` (0x1F) : le mot de commande d'une cellule de la carte.
    CellObjSet {
        cell: usize,
        kind: u8,
        page: i32,
        target: i32,
    },
    /// `DoorForce` (0x15) : la porte n° `door` forcée ouverte (1), fermée (2) ou libre (0).
    DoorForce { door: usize, mode: u8 },
    /// `ActorSetTalkTurn` (0x21) : `+0x99` (5 → 2, 4 → 1, sinon 0), personnage présent.
    TalkTurn { actor: usize, mode: u8 },
    /// Rien à jouer : la commande suivante, dans le même appel (un personnage absent du
    /// tableau, `SystemValueGet` déjà rangée…).
    Skip,
    /// `ActorFace` (0x23).
    Face { actor: usize, toward: Toward },
    /// `Talk` (0x1A) : l'orateur, sa réplique développée, la plaque de son nom.
    Talk {
        speaker: usize,
        text: Vec<char>,
        plate: String,
        /// La clé du portrait de l'orateur pour l'expression de la commande (`+6`).
        portrait: Option<super::PortraitKey>,
    },
    /// `Choice` (0x1D) : deux réponses (*Yes* / *No*, `msg_system` 0x138, 0x139, ou des
    /// répliques du script), la réponse dans la variable `var` ; `big` : une réponse de plus
    /// de 6 lettres, la grande liste (état 0x13).
    Choice {
        var: i32,
        big: bool,
        answers: [Option<String>; 3],
        /// Une troisième réponse (`+0x10` ≠ −1).
        three: bool,
    },
    /// `CinescoBars` (0x0A) sans animation : posées (`on`) ou retirées aussitôt.
    Bars { on: bool },
    /// `ActorAnim` (0x20) : séquence, mode (0 une fois, 1 en boucle, 2 attendre la fin), délai.
    Anim {
        actor: usize,
        sequence: i32,
        mode: u8,
        delay: i32,
    },
    /// `End` (0x64).
    End,
    /// `ActorPlace` (0x26) : genre (6 : non solide), place relative ou absolue en cases,
    /// orientation (−1 : gardée).
    Place {
        actor: usize,
        kind: u8,
        relative: bool,
        x: i32,
        y: i32,
        facing: i32,
    },
    /// `ActorMove` (0x27) : une marche vers une case (absolue), orientation imposée (5 :
    /// aucune), vitesse (`fx32` par tour).
    Move {
        actor: usize,
        x: i32,
        y: i32,
        facing: i32,
        speed: i32,
        /// Genre 1 : la case est relative à celle du pas d'avant (ou à la sienne).
        relative: bool,
    },
    /// `ActorMove` (0x27) de genres 2 et 3 : vers le passage d'arrivée de la case `x`, `y` ;
    /// genre 2 (`walk` faux) : posé en retrait, puis marche jusqu'à la case ; genre 3 : marche
    /// jusqu'à la case, puis ressort par le passage le plus proche et disparaît (mode 9).
    MoveMarker {
        actor: usize,
        x: i32,
        y: i32,
        facing: i32,
        speed: i32,
        walk: bool,
    },
    /// `ActorRouteTurn` (0x28) : un pas « attendre tourné » au trajet : l'orientation (−1 :
    /// aucune ; `toward` : regarder ce personnage), la durée (tours × 2).
    RouteTurn {
        actor: usize,
        facing: i32,
        duration: i32,
        toward: Option<usize>,
    },
    /// `SetBehavior` (0x29) : le mode `+0xD8`.
    Behavior { actor: usize, mode: u8 },
    /// `ActorWaitIdle` (0x2A) : attendre le retour du personnage au mode 0 ; genre 10
    /// (`off_screen`) : ou qu'il soit sorti de l'écran.
    WaitIdle { actor: usize, off_screen: bool },
    /// `PartyFormation` (0x41) : le groupe du joueur rangé selon le code de formation `code`
    /// (1 à 0x14) autour de la case (`x`, `y`).
    PartyFormation { code: i32, x: i32, y: i32 },
    /// `PartyFollow` (0x25) : mode 1, `actor` détaché (sur une case) ; modes 0 et 2, il suit
    /// `leader` (le mode 2 le pose aussi en file derrière la tête du groupe).
    PartyFollow {
        actor: usize,
        leader: Option<usize>,
        mode: u8,
    },
    /// `ActorWarp` (0x14, genre 0) : place en cases, orientation (−1 : gardée).
    Warp {
        actor: usize,
        x: i32,
        y: i32,
        facing: i32,
    },
    /// `SePlay` (0x34, mode 0) : un son nommé, passe aussitôt ; `fade` : l'opérande `+4` (genre
    /// `+3`), la durée du fondu d'arrêt.
    Sound { name: String, fade: i32 },
    /// `Bgm` (0x33) : le mode (`+2`) et la séquence (−1 : « STOP » ; `None` : « CURRENT », la
    /// musique de la carte), déjà traduite.
    Bgm { mode: u8, seq: Option<i32> },
    /// `Wait` (0x2C) : la durée, comptée de 2 en 2.
    Wait(u32),
    /// `BattleStart` (0x2D) : l'adversaire (`0x021671B8`), les règles (`0x021671C8`), la
    /// variable du résultat (`0x021671D8`).
    Battle(Battle),
    /// `Mosaic` (0x3B) : vers le niveau `to` en `length / 2` pas ; attend la fin si `wait`.
    Mosaic { to: i32, length: i32, wait: bool },
    /// `PalFade` (0x3C) : le groupe de palettes `group` vers le niveau `target` (0 : couleurs
    /// intactes, 0x1F : teinte pleine) en `duration` tours, mélange `mode` de `PaletteBlend`
    /// (6 : celui d'avant) ; attend la fin si `wait`.
    PalFade {
        group: u8,
        mode: u8,
        target: i32,
        duration: i32,
        wait: bool,
    },
    /// `BgScrollStop` (0x3E) : les trajets de défilement effacés et arrêtés.
    BgScrollStop,
    /// `BgScrollPreset` (0x3F), groupe 1, préréglage n° 11 : le tangage de la carte, `frames`
    /// tours par étape.
    BgScrollSway { frames: i32 },
    /// `BgScrollRun` (0x40) mode 2 : les trajets mis en route, en boucle.
    BgScrollLoop,
    /// `ScreenFade` (0x09) : genre (0 entrée noire, 2 sortie noire…), durée (1 à 5).
    Fade { kind: u8, length: u8 },
    /// `ActorShow` (0x12) : présence.
    Show { actor: usize, present: bool },
    /// `PartGive` (0x31) mode 0 : donner `count` pièces nommées `name` du genre `genre` (5, 8 à
    /// 14), avec l'annonce de l'écran du bas (état 0x24).
    /// `PartDirt` (0x39) mode 1 : toutes les pièces au niveau de saleté `level` (0 ou 1 :
    /// propres), puis l'écran du bas éteint et rallumé sur le Robo (état 0x24).
    DirtSet { level: i32 },
    /// `PortraitShow` (0x17) : le portrait de l'orateur `actor` avec son expression, demandé
    /// quand aucun n'est en cours ; rend 0.
    PortraitShow {
        actor: usize,
        portrait: Option<super::PortraitKey>,
    },
    /// `Bg3AutoScroll` (6) : la mer qui défile seule, ou non.
    SeaScroll { on: bool },
    /// `ActorSetSolid` (0x22) : le personnage solide ou non (`+0x65`), s'il est présent.
    SetSolid { actor: usize, solid: bool },
    /// `PartGive` (0x31) mode 1 : retirer `count` pièces nommées `name` du genre `genre`, sans
    /// annonce, puis la suite (rend 1).
    PartTake {
        genre: u32,
        name: String,
        count: i32,
    },
    PartGive {
        genre: u32,
        name: String,
        count: i32,
    },
}

/// L'annonce d'une pièce obtenue (`PartGive`, état 0x24 du directeur) `[CRA][code lu ; CONFIRMÉ
/// EXP-071]`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PartGet {
    /// `D + 0x110C` : 0 au repos, 1 l'écran du bas s'éteint (puis change de fiche), 2 la fiche
    /// de la pièce montrée, le message attend A.
    pub step: u8,
    /// `D + 0x1110` (et `+0x1118`, `+0x111C`) : la pièce montrée (genre, nom) ; `None` : la vue
    /// du Robo.
    pub shown: Option<(u32, String)>,
    /// `D + 0x1114` : ce que l'écran montrera une fois éteint.
    pub next: Option<(u32, String)>,
    /// Le défilement horizontal de BG0 du haut (la petite fenêtre « You got the … »), tel que
    /// le registre le prend (pixels), et son glissement en cours (`BgEffectStartScroll(1, 1,
    /// 16, …)`) : compteur (images), départ et arrivée (20.12).
    pub hofs: i32,
    pub slide: Option<(i32, i32, i32)>,
    /// Ce que `AdvLowerPanelWindowUpdate` a posé sur l'écran du haut : WIN0 (gauche, droite) et
    /// BG0 montré dedans ; `None` : les fenêtres de la carte.
    pub window: Option<((i32, i32), bool)>,
}

/// Le glissement de la petite fenêtre : 16 images, de −256 à 0 à l'entrée, de 0 à 256 à la
/// sortie ; la fenêtre couvre les colonnes 6 à 25 de BG0 (x = 48 à 208) `[CRA][code lu ;
/// CONFIRMÉ EXP-071]`.
pub const SLIDE_FRAMES: i32 = 16;
pub const SLIDE_SPAN: i32 = 0x10_0000;
const WINDOW_SPAN: (i32, i32) = (0x30, 0xD0);

impl PartGet {
    /// `BgEffectStartScroll(1, 1, 16, −from, 0, −to, 0, 0)` sur BG0 du haut.
    pub fn start_slide(&mut self, from: i32, to: i32) {
        self.slide = Some((0, from, to));
    }

    /// Un tour : `BgEffectStepBoth(2)` pour BG0 du haut (le glissement avance de 2 images et
    /// finit quand il dépasse sa durée ; sa place, `VEC_Lerp2D` arrondi au poids `EaseSine`,
    /// donne la partie entière au registre ; fini, il s'éteint au pas suivant), puis
    /// `AdvLowerPanelWindowUpdate` : pendant l'annonce, WIN0 suit la fenêtre (bornée à
    /// l'écran) et BG0 n'est montré que dedans ; hors de l'écran, BG0 est caché et WIN0 garde
    /// sa place ; rien au départ (l'écran du bas qui s'éteint, BG0 encore en place).
    pub fn window_step(&mut self) {
        if let Some((counter, from, to)) = self.slide.as_mut() {
            if *counter > SLIDE_FRAMES {
                self.slide = None;
            } else {
                *counter = (*counter + 2).min(SLIDE_FRAMES + 1);
                let w = crate::ending::ease((*counter).min(SLIDE_FRAMES), SLIDE_FRAMES);
                let mix = |v: i32, k: i32| ((i64::from(v) * i64::from(k) + 0x800) >> 12) as i32;
                self.hofs = (mix(*from, 0x1000 - w) + mix(*to, w)) >> 12;
            }
        }
        if self.step == 0 {
            return;
        }
        let x = self.hofs;
        let (left, right) = (WINDOW_SPAN.0 - x, WINDOW_SPAN.1 - x);
        if left < 0x100 && right >= 0 {
            if x != 0 || self.step != 1 {
                self.window = Some(((left.max(0), right.min(0xFF)), true));
            }
        } else {
            let span = self.window.map_or((0, 0xFF), |(span, _)| span);
            self.window = Some((span, false));
        }
    }
}

/// Le combat demandé par `BattleStart`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Battle {
    /// La fiche de l'adversaire (`perform/commander/<nom>`) et celle des règles.
    pub commander: String,
    pub rules: String,
    /// La variable de partie où `GameFlowLoop` pose le résultat (1 victoire, 2 défaite).
    pub result_var: i32,
    /// Une mission (`SubjectBattle` mode 0) : son groupe et son rang compté depuis 0 dans la
    /// table des sujets (`0x021671DC`, `0x021671DD`) ; l'adversaire et les règles sont ceux de
    /// sa ligne (`hadron_assets::mission`), les noms ci-dessus restent vides. Le résultat :
    /// 1 gagnée, 2 perdue puis *No*, 0 sortie par *Quit* (EXP-073, missions.md).
    pub mission: Option<(i32, i32)>,
}

/// Une réplique ou une question : la fenêtre reste ouverte entre deux (`0x1A`, `0x19`, `0x17`,
/// `0x16`, `0x1D`, `0x1C` : le second passage de `AdvScriptCmdTalk`).
pub(super) fn keeps_window(code: Option<u8>) -> bool {
    matches!(code, Some(0x1A | 0x19 | 0x17 | 0x16 | 0x1D | 0x1C))
}

/// Le délai de l'aventure entre deux lettres (`TextSetBaseTypeDelay(2)`).
pub const TYPE_DELAY: i32 = 2;

/// Les délais du code de vitesse `08 "S"` et d'un chiffre 0 à 6 (`TextMeasure`) `[CRA][code lu ;
/// CONFIRMÉ EXP-073]` (relevé `type_probe.lua` : `S0` à l'image 14 957, délai 7, compteur 2).
const SPEED_DELAYS: [i32; 7] = [7, 10, 15, 30, 60, 120, 44];

/// Les places des arguments numériques d'un message développé (`TextExpandMessageCodes`, codes
/// 0x11 et 0x16) : un nombre, un montant d'argent. La réplique les remplace, dans l'ordre, par
/// les variables de partie 0x2A à 0x2D (`AdvScriptCmdTalk` : `TextSetNumberArg`).
pub const NUMBER_ARG: char = '\u{E011}';
pub const MONEY_ARG: char = '\u{E016}';
/// La place d'un sous-message (code 0x13) : le nom d'un plat, d'un diorama, d'un joueur.
pub const STRING_ARG: char = '\u{E013}';
/// Ce que `MsgGetText` rend pour un n° d'un autre fichier que celui chargé (`0x020C4DA8`).
pub const NO_TEXT: [char; 2] = ['\u{81}', '\u{63}'];

thread_local! {
    /// La langue de l'argent (13.4) : 0, le jeu USA ; 2 à 5, une langue de la ROM Europe, dans
    /// l'ordre des langues de la console (2 français, 3 allemand, 4 italien, 5 espagnol). Posée à
    /// chaque tour par l'aventure d'après la langue chargée (pas le réglage, appliqué au premier
    /// moment libre) ; propre à chaque fil.
    static MONEY_LANGUAGE: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

/// Pose la langue de l'argent (sur ce fil) : voir [`format_money`].
pub fn set_money_language(code: u8) {
    MONEY_LANGUAGE.set(code);
}

/// La langue de l'argent (sur ce fil) : 0, le jeu USA ; 2 à 5, la ROM Europe.
pub fn money_language() -> u8 {
    MONEY_LANGUAGE.get()
}

/// `FormatMoney`, dans la langue de l'argent ([`money_language`]) :
/// - **le jeu USA** (`0x02061538`) `[CRA][code lu]` : « $ », au moins trois chiffres, un point
///   avant les deux derniers, une virgule 6 signes avant la fin quand « $ » et les chiffres en
///   font au moins 7 (« $5.00 », « $1,234.56 ») ;
/// - **la ROM Europe** (`0x020617F4`, puis `0x02061898` pour le nombre) `[CRA][code lu, ROM
///   Europe]` : les **cents** entiers (`%d`, aucune décimale), un séparateur toutes les trois
///   chiffres depuis la droite — une espace en français et en allemand, un point en italien et
///   en espagnol —, puis une espace et « ¢ » (code `0xA2` de la police Europe) : « 638 ¢ »,
///   « 1 234 ¢ », « 1.234 ¢ ».
///
/// Le même écrit que `hadron_client::text::money`, pour les répliques.
pub fn format_money(cents: i32) -> String {
    match money_language() {
        lang @ 2..=5 => {
            let digits = cents.to_string();
            let sep = if lang <= 3 { ' ' } else { '.' };
            let mut out = String::new();
            for (k, c) in digits.chars().enumerate() {
                let left = digits.len() - k;
                if k > 0
                    && left.is_multiple_of(3)
                    && c.is_ascii_digit()
                    && out.ends_with(|p: char| p.is_ascii_digit())
                {
                    out.push(sep);
                }
                out.push(c);
            }
            format!("{out} \u{a2}")
        }
        _ => usa_money(cents),
    }
}

fn usa_money(cents: i32) -> String {
    let mut s = format!("${cents:03}");
    let long = s.len() >= 7;
    s.insert(s.len() - 2, '.');
    if long {
        s.insert(s.len() - 6, ',');
    }
    s
}

/// Le message `text` avec ses arguments écrits (`TextExpandMessageCodes`) : le k-ième nombre (au
/// plus 4) prend `numbers[k]`, en chiffres ou en argent, le k-ième sous-message `strings[k]`,
/// dont les nombres repartent du premier ; au-delà, rien n'est écrit. (Aucun sous-message n'en
/// contient un autre.)
pub fn with_args(text: &[char], numbers: [i32; 4], strings: &[Vec<char>]) -> Vec<char> {
    let mut out = Vec::with_capacity(text.len());
    let (mut k, mut s) = (0, 0);
    for &c in text {
        match c {
            STRING_ARG => {
                if let Some(sub) = strings.get(s) {
                    out.extend(with_args(sub, numbers, &[]));
                }
                s += 1;
            }
            NUMBER_ARG | MONEY_ARG => {
                if let Some(&value) = numbers.get(k) {
                    let written = if c == MONEY_ARG {
                        format_money(value)
                    } else {
                        value.to_string()
                    };
                    out.extend(written.chars());
                }
                k += 1;
            }
            _ => out.push(c),
        }
    }
    out
}

/// La machine à écrire (`TextPrintf`, le contexte `0x020D834C`) sur une réplique.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Typer {
    pub text: Vec<char>,
    /// La lecture (`ctx + 0x18`), le compteur entre deux lettres (`+0x14`), tout d'un coup
    /// jusqu'à la prochaine attente (`+0x1C`).
    pub pos: usize,
    pub step: i32,
    pub fast: bool,
    /// Le délai entre deux lettres (`+0x2D`) : [`TYPE_DELAY`], le délai de référence
    /// (`+0x2E`), sauf après un code de vitesse `08 "S"`.
    pub delay: i32,
    /// Le début de la page montrée (une attente `P` relâchée la tourne au caractère suivant).
    pub page_start: usize,
    /// Ce que la réplique d'avant a laissé sur la page (finie par `W`, sans effacement en
    /// attente) : le jeu écrit la suite à la plume, sur la même page, jusqu'au prochain
    /// changement de page `[CRA][code lu ; CONFIRMÉ EXP-073]` (« ...I like », image 19 488).
    pub carried: Vec<char>,
    pub page_reset_pending: bool,
    /// En attente de A ou B (le curseur dans le coin).
    pub waiting: bool,
    pub done: bool,
    /// Le dernier motif de secousse lu par cet appel (`08 "L"` et son chiffre,
    /// `TextBoxShakeSetPattern`), que le directeur pose sur son trajet de défilement.
    pub shake: Option<usize>,
    /// Le son demandé par cet appel (`08 "E"` et son caractère, le n° du son commun + 7 :
    /// `SoundCommonSePlay(1, n)`), que le directeur passe au son.
    pub sound: Option<u8>,
    /// L'orateur parle (`+0x24` du contexte du texte, `08 "K"` : 0 le coupe, 1 le remet) : tant
    /// qu'il est baissé, l'écriture n'ouvre pas la bouche du portrait (`AdvMsgTypeStep`).
    pub talking: bool,
}

impl super::SceneState {
    /// `OwnedPartsAddByName` : `count` pièces données (négatif : retirées), de 0 à 99 pour les
    /// dioramas et les objets, possédée ou non pour les autres ; le client les range dans la
    /// partie (`gifts`).
    pub fn add_parts(&mut self, genre: u32, name: String, count: i32) {
        if let Some(c) = self.part_counts.get_mut(&(genre, name.clone())) {
            let top = if genre >= 13 { 99 } else { 1 };
            *c = (*c + count.clamp(-99, 99)).clamp(0, top);
        }
        self.gifts.push((genre, name, count));
    }
}

/// `AdvMessageEnsureEndCode` `[CRA][code lu ; CONFIRMÉ EXP-071]` : un message qui ne finit ni
/// par une attente `W`, ni par une page `P`, ni par un effacement `C` reçoit `P` (attendre A,
/// puis tourner la page). Devant une `question` (mode 1), la fin devient `W` : la page reste
/// sous la liste des réponses. (Le jeu préfixe aussi un message réduit à un code d'attente :
/// aucune réplique n'est dans ce cas.)
pub fn with_end_wait(mut text: Vec<char>, question: bool) -> Vec<char> {
    let n = text.len();
    let ends = n > 2
        && text[n - 3] == '\u{8}'
        && matches!(text[n - 2], 'W' | 'P' | 'C')
        && text[n - 1] == ' ';
    if ends && question {
        text[n - 2] = 'W';
    } else if n > 2 && !ends {
        text.extend(['\u{8}', if question { 'W' } else { 'P' }, ' ']);
    }
    text
}

impl Typer {
    /// Une réplique neuve : le compteur part plein. À la fin de chaque message,
    /// `AdvMsgTypeStep` appelle `TextSetTypeDelay(0)` (le compteur reste à 0), puis
    /// `AdvScriptCmdTalk` appelle `TextSetBaseTypeDelay(2)`, qui pose le compteur à 2 puisqu'il
    /// est à 0 : la première lettre s'écrit au premier appel `[CRA][code lu ; CONFIRMÉ EXP-071]`.
    pub fn new(text: Vec<char>) -> Self {
        Self {
            text,
            pos: 0,
            step: TYPE_DELAY,
            fast: false,
            delay: TYPE_DELAY,
            page_start: 0,
            carried: Vec::new(),
            page_reset_pending: true,
            waiting: false,
            done: false,
            shake: None,
            sound: None,
            talking: true,
        }
    }

    /// Les caractères de la page montrée : ce qui reste de la réplique d'avant, puis la
    /// réplique de son début de page à la lecture.
    pub fn page(&self) -> Vec<char> {
        let end = if self.done { self.text.len() } else { self.pos };
        let mut page = self.carried.clone();
        page.extend_from_slice(&self.text[self.page_start.min(end)..end]);
        page
    }

    /// Un appel de `TextPrintf` (une fois par tour, état 7) ; `pressed` les touches appuyées et
    /// `held` les tenues de ce tour. Rend vrai quand la réplique est finie.
    pub fn print(&mut self, pressed: u16, held: u16) -> bool {
        if self.done {
            return true;
        }
        self.waiting = false;
        let mut kind = Kind::None;
        let mut wrote = 0;
        loop {
            if self.pos >= self.text.len() {
                break;
            }
            if !self.fast && self.step < self.delay && wrote >= 0 {
                break;
            }
            // `TextApplyPendingPageReset`, avant chaque caractère : la page effacée et le compteur
            // à 0 ; une réplique neuve qui commence par un code (`08 L1`) le lit seul, la lettre
            // suivante attend son délai `[CRA][code lu ; CONFIRMÉ EXP-073 : sonde, image 51 812]`.
            if self.page_reset_pending {
                self.page_reset_pending = false;
                self.page_start = self.pos;
                self.carried.clear();
                self.step = 0;
            }
            let c = self.text[self.pos];
            match c {
                '\n' => {
                    kind = Kind::Newline;
                    self.step = TYPE_DELAY;
                    self.pos += 1;
                }
                '\u{8}' => {
                    kind = Kind::Code;
                    let code = self.text.get(self.pos + 1).copied();
                    if matches!(code, Some('W' | 'P')) {
                        // `TextHandleWaitCode` : A ou B nouvellement appuyés relâchent l'attente.
                        self.waiting = true;
                        if pressed & (keys::A | keys::B) != 0 {
                            if code == Some('P') {
                                self.page_reset_pending = true;
                            }
                            self.pos += 3;
                            self.step = 0;
                            self.fast = false;
                            self.waiting = false;
                            if self.pos >= self.text.len() {
                                self.finish();
                                return true;
                            }
                        }
                        return false;
                    }
                    // `TextMeasure`, `S` : un chiffre 0 à 6 fait du délai en cours le compteur et
                    // prend un délai de la table ; `!` remet le délai de référence aux deux.
                    if code == Some('S') {
                        match self.text.get(self.pos + 2) {
                            Some('!') => (self.step, self.delay) = (TYPE_DELAY, TYPE_DELAY),
                            Some(&d @ '0'..='6') => {
                                self.step = self.delay;
                                self.delay = SPEED_DELAYS[d as usize - '0' as usize];
                            }
                            _ => {}
                        }
                    }
                    if code == Some('L')
                        && let Some(&d @ '0'..='9') = self.text.get(self.pos + 2)
                    {
                        self.shake = Some(d as usize - '0' as usize);
                    }
                    // `TextMeasure`, `K` : « 0 » baisse le drapeau, tout autre caractère le lève.
                    if code == Some('K') {
                        self.talking = self.text.get(self.pos + 2) != Some(&'0');
                    }
                    // `TextMeasure`, `E` : le son commun n° caractère − 7.
                    if code == Some('E')
                        && let Some(n) = self
                            .text
                            .get(self.pos + 2)
                            .and_then(|&c| (c as u32).checked_sub(7))
                    {
                        self.sound = u8::try_from(n).ok();
                    }
                    self.pos += 3;
                }
                '\u{b}' | '\u{c}' => {
                    kind = Kind::Code;
                    self.pos += 3;
                }
                _ => {
                    kind = Kind::Glyph;
                    self.pos += 1;
                    self.step = 0;
                    wrote += 1;
                }
            }
            if self.pos >= self.text.len() {
                break;
            }
        }
        if self.pos >= self.text.len() {
            self.finish();
            return true;
        }
        // A, B appuyés ou L tenu pendant l'écriture : le reste d'un coup jusqu'à l'attente.
        if kind != Kind::Code
            && !self.fast
            && (pressed & (keys::A | keys::B) != 0 || held & keys::L != 0)
        {
            self.fast = true;
        }
        if kind != Kind::Code {
            self.step += 1;
        }
        false
    }

    /// `TextResetReadPos` à la fin du message.
    fn finish(&mut self) {
        self.done = true;
        self.step = 0;
        self.waiting = false;
    }
}

/// Le genre du dernier caractère lu par un appel (`local_40`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    None,
    Newline,
    Code,
    Glyph,
}

/// L'état d'une scène en cours (`+0x2D8` le compteur, `+0x308` le second passage d'une
/// réplique) ; la place dans le script est celle du lecteur ([`super::director::Program`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    pub counter: u32,
    pub second_pass: bool,
    pub typer: Option<Typer>,
    /// La page laissée par la dernière réplique finie sans effacement en attente (voir
    /// [`Typer::carried`]) ; oubliée quand la fenêtre se ferme.
    pub carried: Vec<char>,
    /// La fenêtre a été ouverte pour la réplique qui vient : déjà vide, aucun effacement de
    /// page n'est en attente.
    pub fresh_window: bool,
    /// L'orateur de la réplique qui s'écrit, et la plaque du dernier orateur.
    pub speaker: Option<usize>,
    pub plate: String,
    /// Le combat demandé (`BattleStart`).
    pub battle: Option<Battle>,
    /// La variable où la liste de la question écrit la réponse (`D + 0x334`).
    pub choice_var: Option<i32>,
}

impl Script {
    pub fn new(plate: &str) -> Self {
        Self {
            counter: 0,
            second_pass: false,
            typer: None,
            carried: Vec::new(),
            fresh_window: false,
            speaker: None,
            plate: plate.to_owned(),
            battle: None,
            choice_var: None,
        }
    }

    /// `AdvScriptCmdDelayReady(commande, mode)` : `token` le jeton `D + 0x1C8` ; le mode 3 le
    /// pose à 100.
    pub fn delay_ready(
        &mut self,
        code: Option<u8>,
        wait_kind_ten: bool,
        mode: u8,
        token: &mut i32,
    ) -> bool {
        let Some(code) = code else {
            return true;
        };
        let ready = match mode {
            0 => !matches!(code, 0x0E | 0x20 | 0x23 | 0x26 | 0x29 | 0x2A) || self.counter > 7,
            1 => !matches!(code, 0x0E | 0x20 | 0x23 | 0x2A) || self.counter > 7,
            2 => code != 0x1A || *token > 3,
            3 => {
                *token = 100;
                true
            }
            _ => {
                if (code == 0x2A && wait_kind_ten) || code == 0x64 || code == 0x2C {
                    true
                } else {
                    self.counter > 3
                }
            }
        };
        if mode != 2 && mode != 3 && !ready {
            self.counter += 1;
        }
        ready
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L'argent dans chaque langue : le jeu USA (« $6.38 ») ; la ROM Europe en cents, ses
    /// séparateurs de milliers (espace en français et en allemand, point en italien et en
    /// espagnol), puis « ¢ ».
    #[test]
    fn money_is_written_in_each_language() {
        assert_eq!(format_money(638), "$6.38");
        let europe = |lang: u8, cents: i32| {
            set_money_language(lang);
            let s = format_money(cents);
            set_money_language(0);
            s
        };
        assert_eq!(europe(2, 638), "638 \u{a2}");
        assert_eq!(europe(2, 1234), "1 234 \u{a2}");
        assert_eq!(europe(3, 123_456), "123 456 \u{a2}");
        assert_eq!(europe(4, 1_234_567), "1.234.567 \u{a2}");
        assert_eq!(europe(5, 0), "0 \u{a2}");
        assert_eq!(
            format_money(123_456),
            "$1,234.56",
            "la langue reste propre à l'appel"
        );
    }

    /// Les répliques du perroquet (`08 E :` en tête, le son 51) et le « Hmm... » (`08 K0`), comme
    /// la sonde `text_probe.lua` : sur une page à effacer, l'appel qui lit le code ne tape rien ;
    /// la première lettre vient au quatrième appel, puis une lettre tous les deux appels.
    #[test]
    fn a_leading_code_delays_the_first_letter() {
        let mut t = Typer::new(text("\u{8}E:Wi\u{8}P "));
        t.page_reset_pending = true;
        let mut typed = Vec::new();
        for _ in 0..6 {
            t.print(0, 0);
            typed.push(t.pos);
        }
        assert_eq!(
            typed,
            [3, 3, 3, 4, 4, 5],
            "la place de lecture, appel par appel"
        );
        assert_eq!(t.sound, Some(51), "le cri du perroquet");
        assert!(t.talking);
        let mut t = Typer::new(text("\u{8}K0Hmm\u{8}K1\u{8}P "));
        t.page_reset_pending = true;
        t.print(0, 0);
        assert!(!t.talking, "la bouche fermée pendant « Hmm »");
    }

    /// Le prix d'ANDRO (« $5.00 to clean. ») et un nombre ; les montants longs prennent une
    /// virgule.
    #[test]
    fn message_args_are_written_in_order() {
        let expand = |text: String, strings: &[&str]| -> String {
            let text: Vec<char> = text.chars().collect();
            let strings: Vec<Vec<char>> = strings.iter().map(|s| s.chars().collect()).collect();
            with_args(&text, [500, 12, 0, 0], &strings).iter().collect()
        };
        assert_eq!(
            expand(format!("{MONEY_ARG} to clean, {NUMBER_ARG} left."), &[]),
            "$5.00 to clean, 12 left."
        );
        // Les sous-messages ont leur propre compte.
        assert_eq!(
            expand(
                format!("A: {STRING_ARG} {MONEY_ARG}, B: {STRING_ARG}"),
                &["Curry", "Rice"]
            ),
            "A: Curry $5.00, B: Rice"
        );
        assert_eq!(format_money(40), "$0.40");
        assert_eq!(format_money(123_456), "$1,234.56");
    }

    fn text(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    #[test]
    fn a_line_before_a_question_ends_with_a_wait() {
        assert_eq!(with_end_wait(text("Hi!"), false), text("Hi!\u{8}P "));
        assert_eq!(with_end_wait(text("Hi!"), true), text("Hi!\u{8}W "));
        assert_eq!(with_end_wait(text("Hi!\u{8}P "), true), text("Hi!\u{8}W "));
        assert_eq!(with_end_wait(text("Hi!\u{8}C "), false), text("Hi!\u{8}C "));
    }

    #[test]
    fn one_letter_every_two_calls_then_the_wait() {
        let mut t = Typer::new(text("ab\u{8}P "));
        // Appel 1 : « a » (le compteur part plein), puis une lettre tous les deux appels : 3 « b ».
        assert!(!t.print(0, 0));
        assert_eq!(t.page(), &['a'][..]);
        assert!(!t.print(0, 0));
        assert_eq!(t.page(), &['a'][..]);
        assert!(!t.print(0, 0));
        assert_eq!(t.page(), &['a', 'b'][..]);
        // L'attente : rien sans A, la fin avec A.
        assert!(!t.print(0, 0));
        assert!(!t.print(0, 0));
        assert!(t.waiting);
        assert!(t.print(keys::A, keys::A));
    }

    #[test]
    fn a_speed_code_holds_the_first_letter_until_its_delay() {
        // `S0` : le compteur prend l'ancien délai (2), le délai passe à 7 ; le compteur monte
        // d'un cran par appel (sauf à celui qui lit le code) : « a » au 7e appel, comme le jeu
        // (relevé de l'image 14 957).
        let mut t = Typer::new(text("\u{8}S0a\u{8}S!b\u{8}P "));
        for _ in 0..6 {
            assert!(!t.print(0, 0));
            assert!(!t.page().contains(&'a'));
        }
        assert_eq!((t.step, t.delay), (7, 7));
        assert!(!t.print(0, 0));
        assert_eq!(t.page().last(), Some(&'a'));
        // Après « a », le compteur repart de 0 et doit revenir à 7 avant toute lecture, code
        // compris : `S!` (délai et compteur à 2) et « b » viennent 7 appels plus tard.
        for _ in 0..6 {
            assert!(!t.print(0, 0));
            assert!(!t.page().contains(&'b'));
        }
        assert!(!t.print(0, 0));
        assert_eq!(t.delay, TYPE_DELAY);
        assert!(t.page().contains(&'b'));
    }

    #[test]
    fn a_new_reply_opening_on_a_code_reads_it_alone() {
        // L'effacement de page de la réplique neuve remet le compteur à 0 : le code seul au
        // premier appel, « I » trois appels plus tard (la sonde du jeu, images 51 812 à 51 818).
        let mut t = Typer::new(text("\u{8}L1I\u{8}P "));
        assert!(!t.print(0, 0));
        assert_eq!((t.pos, t.step, t.shake), (3, 0, Some(1)));
        assert!(!t.print(0, 0));
        assert!(!t.print(0, 0));
        assert_eq!(t.pos, 3);
        assert!(!t.print(0, 0));
        assert_eq!(t.page().last(), Some(&'I'));
    }

    #[test]
    fn a_newline_writes_the_next_letter_at_once() {
        let mut t = Typer::new(text("a\nb\u{8}P "));
        t.print(0, 0);
        assert_eq!(t.page(), &['a'][..]);
        t.print(0, 0);
        t.print(0, 0);
        assert_eq!(t.page(), &['a', '\n', 'b'][..]);
    }

    #[test]
    fn a_during_writing_writes_the_rest_at_the_next_call() {
        let mut t = Typer::new(text("abcd\u{8}P "));
        t.print(keys::A, keys::A);
        assert!(t.fast);
        t.print(0, 0);
        assert_eq!(t.page(), &['a', 'b', 'c', 'd'][..]);
        assert!(t.waiting);
    }
}
