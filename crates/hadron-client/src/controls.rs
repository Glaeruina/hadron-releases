//! Les commandes : du clavier et de la manette du PC aux touches de la DS (Phase 5,
//! sous-étape 5, palier 3).
//!
//! Image : un **traducteur**. La simulation ne connaît que les touches de la DS (`Buttons`) ;
//! ici, on traduit « Z enfoncé » ou « bouton A de la manette Xbox » en « haut de la croix »
//! ou « A ». Le combat ne voit jamais d'où vient l'appui.
//!
//! Placement choisi par le développeur (2026-11-15) : ZQSD pour la croix, Tab pour la
//! caméra ; le reste autour de ZQSD, la manette par le **nom** des boutons.
//!
//! | DS | Rôle (glossaire) | Clavier | Manette Xbox |
//! |---|---|---|---|
//! | croix | se déplacer | Z Q S D | croix, stick gauche |
//! | A | saut, airdash en l'air | Espace | A |
//! | B | arme | J | B |
//! | X | attaque chargée (EXP-031) | K | X |
//! | Y | caméra d'Items (Y tenu + croix, EXP-067) | U | Y |
//! | L | pods | A | LB |
//! | R | bombe | E | RB |
//! | Select | caméra | Tab | View |
//! | Start | pause | Entrée | Menu |
//! | écran tactile | Fusion pure (EXP-032), objet d'Items | T | RT |
//!
//! Le stylet n'est pas une touche de la DS : la simulation le reçoit à part
//! (`Pad::read_with`). Choix du développeur (2026-11-25) : Y de la manette redevient Y de la
//! DS, qu'Items emploie (la caméra libre : Y tenu + croix déplace le point visé) ; le stylet
//! passe sur la gâchette basse droite (RT) (avant, 2026-11-17 : Y était le stylet, la touche Y
//! de la DS croyant ne servir à rien dans CRA).

use gilrs::{Axis, Button, Gamepad};
use hadron_sim::Buttons;
use winit::keyboard::KeyCode;

/// La touche DS d'une touche du clavier.
///
/// Codes **physiques** : on lit la **place** de la touche, pas la lettre imprimée. Leurs noms
/// suivent le clavier américain (QWERTY) : la touche Z d'un AZERTY s'appelle `KeyW`, sa
/// touche Q `KeyA`, sa touche A `KeyQ`. Avantage : les mêmes places sous la main gauche,
/// quel que soit le clavier.
pub fn keyboard_button(code: KeyCode) -> Option<Buttons> {
    Bindings::default().keyboard(code)
}

/// Les touches de la DS, dans l'ordre des tables de [`Bindings`] (et des lignes du menu), celui
/// de [`PAD_BUTTONS`].
pub const DS_BUTTONS: [(Buttons, &str); 12] = [
    (Buttons::A, "A"),
    (Buttons::B, "B"),
    (Buttons::X, "X"),
    (Buttons::Y, "Y"),
    (Buttons::L, "L"),
    (Buttons::R, "R"),
    (Buttons::SELECT, "SELECT"),
    (Buttons::START, "START"),
    (Buttons::UP, "UP"),
    (Buttons::DOWN, "DOWN"),
    (Buttons::LEFT, "LEFT"),
    (Buttons::RIGHT, "RIGHT"),
];

/// Un bouton de manette du remappage. Trois sortes, car gilrs ne voit pas tout :
/// - un bouton qu'il nomme (`"South"` dans le fichier de réglages) ;
/// - une palette arrière n° 1 à 4 des manettes Xbox et compatibles (`{ paddle = 1 }`), que gilrs
///   ne transmet pas : lues à part ([`paddles`]) ;
/// - un bouton qu'il ne nomme pas (`{ code = … }`), par son code brut, propre à la manette et au
///   système (les boutons en plus d'une manette qui n'est pas de type Xbox).
///
/// `untagged` : serde essaie les trois formes dans l'ordre ; les anciens fichiers (des noms
/// seuls) restent lisibles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum PadButton {
    Named(Button),
    Paddle { paddle: u8 },
    Raw { code: gilrs::ev::Code },
}

impl PadButton {
    /// Le bouton d'un appui reçu de gilrs : son nom s'il en a un, sinon son code brut.
    pub fn from_event(button: Button, code: gilrs::ev::Code) -> Self {
        match button {
            Button::Unknown => PadButton::Raw { code },
            button => PadButton::Named(button),
        }
    }

    /// Un bouton réservé au PC (accélération, stylet, écran du bas) ?
    pub fn reserved(self) -> bool {
        matches!(self, PadButton::Named(b) if RESERVED_BUTTONS.contains(&b))
    }

    /// Le nom montré dans le menu.
    pub fn name(self) -> String {
        match self {
            PadButton::Named(button) => pad_name(button).to_owned(),
            PadButton::Paddle { paddle } => format!("Paddle {paddle}"),
            PadButton::Raw { code } => code.to_string(),
        }
    }
}

/// Les touches du clavier et les boutons de la manette de chaque touche de la DS (dans l'ordre
/// de [`DS_BUTTONS`]) : le remappage (Phase 13), rangé dans le fichier de réglages. Le défaut :
/// le placement du tableau en tête du module.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Bindings {
    pub keys: [KeyCode; 12],
    pub pad: [PadButton; 12],
}

impl Default for Bindings {
    fn default() -> Self {
        Bindings {
            keys: [
                KeyCode::Space,
                KeyCode::KeyJ,
                KeyCode::KeyK,
                KeyCode::KeyU,
                KeyCode::KeyQ, // A (AZERTY), à gauche de Z
                KeyCode::KeyE, // E, à droite de Z
                KeyCode::Tab,
                KeyCode::Enter,
                KeyCode::KeyW, // Z (AZERTY)
                KeyCode::KeyS, // S
                KeyCode::KeyA, // Q (AZERTY)
                KeyCode::KeyD, // D
            ],
            pad: PAD_BUTTONS.map(|(button, _)| PadButton::Named(button)),
        }
    }
}

impl Bindings {
    /// La touche DS d'une touche du clavier.
    pub fn keyboard(&self, code: KeyCode) -> Option<Buttons> {
        let k = self.keys.iter().position(|&c| c == code)?;
        Some(DS_BUTTONS[k].0)
    }

    /// Les touches DS tenues sur une manette (la croix aussi au stick gauche) ; les boutons
    /// réservés au PC (menu, accélération, stylet) n'y vont jamais.
    pub fn pad_buttons(&self, pressed: impl Fn(PadButton) -> bool, x: f32, y: f32) -> Buttons {
        (self.pad.iter().zip(DS_BUTTONS))
            .filter(|(button, _)| !button.reserved() && pressed(**button))
            .fold(stick_cross(x, y), |held, (_, (ds, _))| held | ds)
    }

    /// Les touches DS tenues sur une manette branchée ; `paddles` : les palettes arrière tenues
    /// ([`paddles`]).
    pub fn gamepad(&self, pad: &Gamepad<'_>, paddles: u8) -> Buttons {
        let x = pad.value(Axis::LeftStickX);
        let y = pad.value(Axis::LeftStickY);
        let pressed = |button| match button {
            PadButton::Named(b) => pad.is_pressed(b),
            PadButton::Paddle { paddle } => paddles & (1 << (paddle - 1)) != 0,
            PadButton::Raw { code } => pad.state().is_pressed(code),
        };
        self.pad_buttons(pressed, x, y)
    }

    /// La touche DS n° `k` sur la touche du clavier `code` ; celle qui l'avait déjà prend
    /// l'ancienne de `k` (un échange : aucune touche du clavier ne sert deux fois).
    pub fn bind_key(&mut self, k: usize, code: KeyCode) {
        if let Some(other) = self.keys.iter().position(|&c| c == code) {
            self.keys[other] = self.keys[k];
        }
        self.keys[k] = code;
    }

    /// La touche DS n° `k` sur le bouton de manette `button` (un échange, comme au clavier).
    pub fn bind_pad(&mut self, k: usize, button: PadButton) {
        if let Some(other) = self.pad.iter().position(|&b| b == button) {
            self.pad[other] = self.pad[k];
        }
        self.pad[k] = button;
    }
}

/// Les touches du clavier qui ne vont jamais à la DS : Échap (quitter), F1 (le menu), F4 (la
/// mise en page), F5 (l'accélération), F11 (le plein écran), T (le stylet), Maj gauche (l'écran
/// du bas à la demande).
pub const RESERVED_KEYS: [KeyCode; 7] = [
    KeyCode::Escape,
    KeyCode::F1,
    KeyCode::F4,
    KeyCode::F5,
    KeyCode::F11,
    KeyCode::KeyT,
    PEEK_KEY,
];

/// Les boutons de la manette qui ne vont jamais à la DS : l'accélération (L2), le stylet (R2),
/// l'écran du bas à la demande (L3).
pub const RESERVED_BUTTONS: [Button; 3] =
    [Button::LeftTrigger2, Button::RightTrigger2, PEEK_BUTTON];

/// Les palettes arrière tenues sur les manettes Xbox et compatibles (bit `n` : la palette
/// `n + 1`), lues dans `Windows.Gaming.Input` : gilrs n'en transmet rien. Ailleurs : aucune.
#[cfg(windows)]
pub fn paddles() -> u8 {
    use windows::Gaming::Input::Gamepad;
    let Ok(pads) = Gamepad::Gamepads() else {
        return 0;
    };
    // `GamepadButtons` : Paddle1 à Paddle4 sont les bits 14 à 17.
    (0..pads.Size().unwrap_or(0))
        .filter_map(|i| pads.GetAt(i).and_then(|p| p.GetCurrentReading()).ok())
        .fold(0, |held, r| held | ((r.Buttons.0 >> 14) & 0xF) as u8)
}

#[cfg(not(windows))]
pub fn paddles() -> u8 {
    0
}

/// Le nom d'un bouton de manette, celui d'une manette Xbox.
pub fn pad_name(button: Button) -> &'static str {
    match button {
        Button::South => "A",
        Button::East => "B",
        Button::West => "X",
        Button::North => "Y",
        Button::LeftTrigger => "LB",
        Button::RightTrigger => "RB",
        Button::LeftTrigger2 => "LT",
        Button::RightTrigger2 => "RT",
        Button::Select => "View",
        Button::Start => "Menu",
        Button::Mode => "Guide",
        Button::LeftThumb => "L3",
        Button::RightThumb => "R3",
        Button::DPadUp => "Pad up",
        Button::DPadDown => "Pad down",
        Button::DPadLeft => "Pad left",
        Button::DPadRight => "Pad right",
        _ => "?",
    }
}

/// La touche du clavier qui pose le stylet sur l'écran tactile (la Fusion pure).
pub const TOUCH_KEY: KeyCode = KeyCode::KeyT;

/// Le bouton de la manette qui pose le stylet (RT, la gâchette basse droite, sur une manette
/// Xbox).
pub const TOUCH_BUTTON: Button = Button::RightTrigger2;

/// La touche du clavier qui ouvre et ferme le menu des réglages du PC
/// ([`crate::settings_menu`]). Aucun bouton de la manette : le Select reste celui du jeu (choix
/// du développeur, 2026-12-13, après l'avoir essayé sur le menu).
pub const MENU_KEY: KeyCode = KeyCode::F1;

/// La touche du clavier et le bouton de la manette qui, **tenus**, montrent l'écran du bas en
/// grand avec un seul écran ou « grand + petit » (Phase 13, choix du développeur : la touche à
/// la demande, hors combat surtout) : Maj gauche et L3, le clic du stick gauche.
pub const PEEK_KEY: KeyCode = KeyCode::ShiftLeft;
pub const PEEK_BUTTON: Button = Button::LeftThumb;

/// La touche du clavier et le bouton de la manette (L2, la gâchette basse gauche, libre ; R2 est
/// le stylet) qui allument et éteignent l'accélération (Phase 13 ; son facteur est un réglage).
pub const FAST_KEY: KeyCode = KeyCode::F5;
pub const FAST_BUTTON: Button = Button::LeftTrigger2;

/// Le stylet à la manette (Phase 13) : le stick droit déplace une flèche sur l'écran du bas,
/// R2 ([`TOUCH_BUTTON`]) touche à sa pointe. La flèche se montre quand on s'en sert et
/// s'efface après [`PadStylus::SHOWN`] tours sans rien.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PadStylus {
    /// La pointe, en pixels de l'écran du bas.
    pub x: f32,
    pub y: f32,
    /// La pointe du tour d'avant ([`Self::between`]).
    before: (f32, f32),
    /// Les tours qui restent avant que la flèche s'efface.
    shown: u32,
}

impl Default for PadStylus {
    fn default() -> Self {
        PadStylus {
            x: 128.0,
            y: 96.0,
            before: (128.0, 96.0),
            shown: 0,
        }
    }
}

/// La flèche : `X` le contour noir, `o` le blanc, la pointe en haut à gauche.
const POINTER: [&str; 13] = [
    "X", "XX", "XoX", "XooX", "XoooX", "XooooX", "XoooooX", "XooooooX", "XoooXXXX", "XoXoX",
    "XX XoX", "X  XoX", "    XX",
];

impl PadStylus {
    /// 3 secondes (30 tours par seconde).
    pub const SHOWN: u32 = 90;
    /// En dessous de cette inclinaison, le stick est au repos.
    const DEAD_ZONE: f32 = 0.2;
    /// La vitesse à fond, en pixels par tour, de chaque niveau du réglage `stylus_speed` (1 lent,
    /// 2 normal, 3 rapide, 4 très rapide, 5 maximum).
    const SPEEDS: [f32; 5] = [2.5, 4.0, 6.5, 9.5, 24.0];
    /// Le niveau maximum suit une courbe (le carré de l'inclinaison) : à moitié penché, un
    /// quart de sa vitesse (≈ 3 pixels par tour, de quoi viser) ; à fond, l'écran traversé en un
    /// tiers de seconde, le geste d'un vrai stylet.
    const CURVED: u8 = 5;

    /// Un tour : le stick droit (`x` vers la droite, `y` vers le haut, entre −1 et 1) déplace
    /// la pointe (plus vite plus il est penché, à la vitesse du niveau `level`), bornée à
    /// l'écran ; `touching` : R2 enfoncé.
    pub fn tour(&mut self, x: f32, y: f32, touching: bool, level: u8) {
        self.before = (self.x, self.y);
        let level = level.clamp(1, Self::SPEEDS.len() as u8);
        let top = Self::SPEEDS[usize::from(level) - 1];
        let speed = |v: f32| {
            let past = (v.abs() - Self::DEAD_ZONE).max(0.0) / (1.0 - Self::DEAD_ZONE);
            let past = if level == Self::CURVED {
                past * past
            } else {
                past
            };
            past * v.signum() * top
        };
        let (dx, dy) = (speed(x), -speed(y));
        self.x = (self.x + dx).clamp(0.0, 255.0);
        self.y = (self.y + dy).clamp(0.0, 191.0);
        if dx != 0.0 || dy != 0.0 || touching {
            self.shown = Self::SHOWN;
        } else {
            self.shown = self.shown.saturating_sub(1);
        }
    }

    /// La pointe, en pixels entiers.
    pub fn at(&self) -> (i32, i32) {
        (self.x as i32, self.y as i32)
    }

    /// La pointe entre le tour d'avant (`t` = 0) et le dernier (1), pour les images montrées entre
    /// deux tours.
    pub fn between(&self, t: f32) -> (f32, f32) {
        let (x, y) = self.before;
        let t = t.clamp(0.0, 1.0);
        (x + (self.x - x) * t, y + (self.y - y) * t)
    }

    /// Dessine la flèche sur l'écran du bas `bottom` (RGBA, 256 × 192) si elle est montrée.
    pub fn draw(&self, bottom: &mut [u8]) {
        if self.shown == 0 {
            return;
        }
        let (x0, y0) = self.at();
        for (dy, line) in POINTER.iter().enumerate() {
            for (dx, c) in line.bytes().enumerate() {
                let (x, y) = (x0 + dx as i32, y0 + dy as i32);
                let color = match c {
                    b'X' => [0, 0, 0, 255],
                    b'o' => [255, 255, 255, 255],
                    _ => continue,
                };
                if (0..256).contains(&x) && (0..192).contains(&y) {
                    let at = 4 * (y as usize * 256 + x as usize);
                    bottom[at..at + 4].copy_from_slice(&color);
                }
            }
        }
    }
}

/// Le stick droit d'une manette (`x` vers la droite, `y` vers le haut).
pub fn right_stick(pad: &Gamepad<'_>) -> (f32, f32) {
    (pad.value(Axis::RightStickX), pad.value(Axis::RightStickY))
}

/// Le stylet est-il posé d'après une manette branchée.
pub fn gamepad_touching(pad: &Gamepad<'_>) -> bool {
    pad.is_pressed(TOUCH_BUTTON)
}

/// À partir de quelle inclinaison le stick compte comme un appui sur la croix (la croix de
/// la DS est tout ou rien). 0,5 : une diagonale franche (≈ 0,71 sur chaque axe) donne bien
/// deux directions.
pub const STICK_THRESHOLD: f32 = 0.5;

/// Les directions de la croix d'après le stick : `x` vers la droite, `y` vers le **haut**
/// (gilrs retourne l'axe vertical pour qu'il en soit ainsi), chacun entre −1 et 1.
pub fn stick_cross(x: f32, y: f32) -> Buttons {
    let mut cross = Buttons::NONE;
    if x > STICK_THRESHOLD {
        cross = cross | Buttons::RIGHT;
    }
    if x < -STICK_THRESHOLD {
        cross = cross | Buttons::LEFT;
    }
    if y > STICK_THRESHOLD {
        cross = cross | Buttons::UP;
    }
    if y < -STICK_THRESHOLD {
        cross = cross | Buttons::DOWN;
    }
    cross
}

/// Les boutons de la manette (noms gilrs) et la touche DS de chacun. `LeftTrigger` est la
/// gâchette **haute** (LB) ; la basse gauche (LT) s'appelle `LeftTrigger2` et ne sert pas ; la basse droite (RT) pose le stylet.
const PAD_BUTTONS: [(Button, Buttons); 12] = [
    (Button::South, Buttons::A),
    (Button::East, Buttons::B),
    (Button::West, Buttons::X),
    (Button::North, Buttons::Y),
    (Button::LeftTrigger, Buttons::L),
    (Button::RightTrigger, Buttons::R),
    (Button::Select, Buttons::SELECT),
    (Button::Start, Buttons::START),
    (Button::DPadUp, Buttons::UP),
    (Button::DPadDown, Buttons::DOWN),
    (Button::DPadLeft, Buttons::LEFT),
    (Button::DPadRight, Buttons::RIGHT),
];

/// Les touches DS tenues sur une manette : `pressed` dit si un bouton est enfoncé, `x` et
/// `y` sont le stick gauche. Séparé de gilrs pour être testé sans manette branchée.
pub fn pad_buttons(pressed: impl Fn(Button) -> bool, x: f32, y: f32) -> Buttons {
    PAD_BUTTONS
        .iter()
        .filter(|(button, _)| pressed(*button))
        .fold(stick_cross(x, y), |held, (_, ds)| held | *ds)
}

/// Les touches DS tenues sur une manette branchée.
pub fn gamepad_buttons(pad: &Gamepad<'_>) -> Buttons {
    pad_buttons(
        |button| pad.is_pressed(button),
        pad.value(Axis::LeftStickX),
        pad.value(Axis::LeftStickY),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le remappage par défaut est l'ancien placement, touche par touche, au clavier comme à la
    /// manette.
    #[test]
    fn default_bindings_are_the_fixed_placement() {
        let b = Bindings::default();
        for (k, (ds, _)) in DS_BUTTONS.iter().enumerate() {
            assert_eq!(b.keyboard(b.keys[k]), Some(*ds));
            let only = |button: PadButton| button == b.pad[k];
            assert_eq!(b.pad_buttons(only, 0.0, 0.0), *ds);
            let PadButton::Named(named) = b.pad[k] else {
                panic!("défaut : boutons nommés");
            };
            assert_eq!(pad_buttons(|x| x == named, 0.0, 0.0), *ds);
        }
        assert_eq!(b.keyboard(KeyCode::KeyW), Some(Buttons::UP));
        assert_eq!(b.keyboard(KeyCode::Tab), Some(Buttons::SELECT));
        assert_eq!(b.keyboard(KeyCode::KeyT), None);
    }

    /// Le stylet à la manette : le stick au repos ne bouge rien, penché il avance vers la
    /// droite et le haut, borné à l'écran ; la flèche s'efface après trois secondes.
    #[test]
    fn the_pad_stylus_follows_the_right_stick() {
        let mut s = PadStylus::default();
        s.tour(0.1, -0.15, false, 2);
        assert_eq!((s.at(), s.shown), ((128, 96), 0), "zone morte");
        s.tour(1.0, 1.0, false, 2);
        assert_eq!(s.at(), (132, 92));
        // Le niveau rapide va plus loin d'un tour.
        let mut fast = PadStylus::default();
        fast.tour(1.0, 0.0, false, 3);
        assert_eq!(fast.at(), (134, 96));
        // Le maximum : à moitié penché (0,6, soit la moitié passé la zone morte), un quart de
        // sa vitesse ; à fond, toute sa vitesse.
        let mut max = PadStylus::default();
        max.tour(0.6, 0.0, false, 5);
        assert_eq!(max.at(), (134, 96));
        max.tour(1.0, 0.0, false, 5);
        assert_eq!(max.at(), (158, 96));
        for _ in 0..100 {
            s.tour(1.0, 1.0, false, 2);
        }
        assert_eq!(s.at(), (255, 0), "bornée à l'écran");
        for _ in 0..PadStylus::SHOWN {
            s.tour(0.0, 0.0, false, 2);
        }
        assert_eq!(s.shown, 0);
        s.tour(0.0, 0.0, true, 2);
        assert_eq!(s.shown, PadStylus::SHOWN, "R2 la montre");
        // Dessinée : la pointe est noire, en bas à droite du coin elle déborde sans paniquer.
        let mut bottom = vec![0u8; 256 * 192 * 4];
        s.draw(&mut bottom);
        assert_eq!(bottom[4 * 255..4 * 256], [0, 0, 0, 255]);
    }

    /// Une touche déjà prise change de place avec l'ancienne : aucune ne sert deux fois.
    #[test]
    fn binding_a_used_key_swaps_it() {
        let mut b = Bindings::default();
        // B (n° 1) sur Espace, qui était A : A prend J, l'ancienne de B.
        b.bind_key(1, KeyCode::Space);
        assert_eq!(b.keyboard(KeyCode::Space), Some(Buttons::B));
        assert_eq!(b.keyboard(KeyCode::KeyJ), Some(Buttons::A));
        let (thumb, south) = (
            PadButton::Named(Button::RightThumb),
            PadButton::Named(Button::South),
        );
        b.bind_pad(0, thumb);
        assert_eq!(b.pad_buttons(|x| x == thumb, 0.0, 0.0), Buttons::A);
        assert_eq!(b.pad_buttons(|x| x == south, 0.0, 0.0), Buttons::NONE);
        // Une palette arrière : la touche DS la suit.
        let paddle = PadButton::Paddle { paddle: 2 };
        b.bind_pad(1, paddle);
        assert_eq!(b.pad_buttons(|x| x == paddle, 0.0, 0.0), Buttons::B);
    }

    /// Le fichier de réglages : les anciens boutons (des noms seuls) se lisent encore ; une
    /// palette s'écrit et se relit.
    #[test]
    fn pad_buttons_read_back_from_the_settings_file() {
        #[derive(serde::Serialize, serde::Deserialize)]
        struct One {
            pad: [PadButton; 2],
        }
        let old: One =
            toml::from_str("pad = [\"South\", \"LeftTrigger\"]").expect("ancien fichier");
        assert_eq!(old.pad[1], PadButton::Named(Button::LeftTrigger));
        let new = One {
            pad: [
                PadButton::Named(Button::East),
                PadButton::Paddle { paddle: 3 },
            ],
        };
        let text = toml::to_string(&new).expect("écriture");
        let back: One = toml::from_str(&text).expect("relecture");
        assert_eq!(back.pad, new.pad);
    }

    #[test]
    fn zqsd_on_azerty_are_the_cross() {
        assert_eq!(keyboard_button(KeyCode::KeyW), Some(Buttons::UP));
        assert_eq!(keyboard_button(KeyCode::KeyA), Some(Buttons::LEFT));
        assert_eq!(keyboard_button(KeyCode::KeyS), Some(Buttons::DOWN));
        assert_eq!(keyboard_button(KeyCode::KeyD), Some(Buttons::RIGHT));
        assert_eq!(keyboard_button(KeyCode::Tab), Some(Buttons::SELECT));
        // Les flèches ne servent plus.
        assert_eq!(keyboard_button(KeyCode::ArrowUp), None);
    }

    #[test]
    fn stick_is_all_or_nothing() {
        assert_eq!(stick_cross(0.0, 0.0), Buttons::NONE);
        // Un léger effleurement ne compte pas.
        assert_eq!(stick_cross(0.3, -0.2), Buttons::NONE);
        assert_eq!(stick_cross(0.0, 1.0), Buttons::UP);
        assert_eq!(stick_cross(-1.0, 0.0), Buttons::LEFT);
        // Diagonale franche : deux directions.
        assert_eq!(stick_cross(0.71, -0.71), Buttons::RIGHT | Buttons::DOWN);
    }

    #[test]
    fn pad_names_match_the_ds() {
        let only = |b: Button| move |x: Button| x == b;
        assert_eq!(pad_buttons(only(Button::South), 0.0, 0.0), Buttons::A);
        assert_eq!(pad_buttons(only(Button::Select), 0.0, 0.0), Buttons::SELECT);
        assert_eq!(pad_buttons(only(Button::LeftTrigger), 0.0, 0.0), Buttons::L);
        // Y pose le stylet : ce n'est pas une touche de la DS.
        assert_eq!(pad_buttons(only(TOUCH_BUTTON), 0.0, 0.0), Buttons::NONE);
        // La gâchette basse ne fait rien.
        assert_eq!(
            pad_buttons(only(Button::LeftTrigger2), 0.0, 0.0),
            Buttons::NONE
        );
        // Croix et stick ensemble : les directions s'ajoutent.
        assert_eq!(
            pad_buttons(only(Button::DPadUp), 1.0, 0.0),
            Buttons::UP | Buttons::RIGHT
        );
    }
}
