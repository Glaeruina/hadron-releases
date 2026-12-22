//! Le HUD d'un objet reçu, au large (13.6, maquette O1, choix du développeur du 2026-12-21) : la
//! fiche posée sur la carte assombrie. L'objet en 3D et la carte sont dessous
//! ([`crate::part_get::Announcer::wide_shots`]).

use super::shop::Look;
use super::*;

/// Ce qui est reçu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReceivedKind {
    Item,
    Diorama,
    /// Une pièce de Robo ou une arène, par l'onglet de Battle Data (corps, gun, bombe, pod, jambes,
    /// arène).
    Part(usize),
}

impl ReceivedKind {
    /// Ses jauges sont montrées, l'objet à leur gauche ; sinon l'objet est au milieu.
    pub fn has_gauges(self) -> bool {
        matches!(self, ReceivedKind::Part(tab) if GAUGES.get(tab).is_some_and(|g| !g.is_empty()))
    }
}

/// Un objet reçu : ce que dit sa fiche.
#[derive(Clone, Debug)]
pub struct Received {
    pub kind: ReceivedKind,
    /// Le message du jeu sans le nom (« You got the »).
    pub got: String,
    pub card: PartCard,
}

/// L'annonce, pour le HUD d'un tour.
#[derive(Clone, Debug)]
pub struct ReceivedValues {
    /// La fiche (aucune : la carte finit de se rallumer), sa description telle qu'elle est tapée.
    pub received: Option<Received>,
    pub typed: usize,
    /// Le voile : 0 la carte seule, 1 la fiche posée.
    pub veil: f32,
}

const LOOK: Look = Look {
    dark: rgb(0x0c182e),
    edge: rgb(0x7fb0d8),
    soft: rgb(0xa9bdf0),
};
/// Le cadre de la description, et sa hauteur sans elle (un diorama n'a qu'un nom).
const CARD: [f32; 4] = [14.0, 131.0, 314.0, 55.0];
const NAME_ONLY: f32 = 30.0;
/// Le pas de ses lignes, celui du jeu.
const LINE: f32 = 14.0;
/// Le cadre des jauges : son coin, sa largeur, le pas de ses lignes.
const GAUGES_AT: (f32, f32, f32, f32) = (184.0, 14.0, 144.0, 14.0);

impl Painter<'_> {
    pub(super) fn received(&mut self, v: &ReceivedValues) {
        let Some(r) = &v.received else { return };
        self.light *= v.veil;
        let art = self.art;
        // Le message en haut à gauche ; la fiche qui monte du bas.
        let away = 1.0 - crate::shop_wide::eased(v.veil);
        let tag = [
            14.0,
            6.0 - 24.0 * away,
            self.width(&r.got, BIG) + 14.0,
            18.0,
        ];
        self.shop_frame(&LOOK, tag, 4.0, false);
        self.text(&r.got, tag[0] + 7.0, tag[1] + 3.0, BIG, GOLD, true);
        if r.kind.has_gauges()
            && let ReceivedKind::Part(tab) = r.kind
        {
            self.received_gauges(tab, &r.card);
        }
        let low = 70.0 * away;
        let [x, y, w, h] = CARD;
        // (Son bas ne bouge pas.)
        let empty = r.card.description.is_empty();
        let (y, h) = if empty {
            (y + h - NAME_ONLY, NAME_ONLY)
        } else {
            (y, h)
        };
        let y = y + low;
        self.shop_frame(&LOOK, [x, y, w, h], 6.0, false);
        // Le nom : son symbole, sa plaque à cheval sur le bord du cadre.
        let icon = match r.kind {
            ReceivedKind::Part(tab) => &art.records[2 + tab.min(5)],
            ReceivedKind::Item | ReceivedKind::Diorama => &art.items[0],
        };
        self.shop_scaled(icon, [x + 6.0, y - 14.0, 24.0, 24.0], 1.0);
        let plate = [
            x + 33.0,
            y - 13.0,
            self.width(&r.card.name, BIG).max(110.0) + 18.0,
            21.0,
        ];
        self.shop_frame(&LOOK, plate, 4.0, false);
        self.text(&r.card.name, plate[0] + 9.0, plate[1] + 4.5, BIG, INK, true);
        if let Some(style) = r.card.style {
            self.style_tag(style, x + w - 6.0, y - 10.0);
        }
        // La description, lettre à lettre comme dans le jeu, sur ses propres lignes ; toute à la
        // taille où la plus longue laisse sa place à « A ».
        let ok = self.hint_width(&["A"], "OK", MID);
        let room = w - 24.0 - ok;
        let lines = r.card.description.split('\n');
        let fits = lines.clone().all(|l| self.width(l, BIG) <= room);
        let k = if fits { BIG } else { MID };
        let mut left = v.typed;
        for (n, line) in lines.enumerate() {
            let shown: String = line.chars().take(left).collect();
            // (Le passage à la ligne compte pour une lettre.)
            left = left.saturating_sub(line.chars().count() + 1);
            let at = y + 11.0 + LINE * n as f32 + 6.0 * (1.0 - k);
            self.text(&shown, x + 10.0, at, k, INK, true);
        }
        self.hint(&["A"], "OK", x + w - 6.0 - ok, y + h - 14.0, MID);
        self.hit(
            [0.0, 0.0, W, H],
            HitTarget::Key(hadron_sim::Buttons::A.bits()),
        );
    }

    /// Les jauges d'une pièce et l'attaque chargée d'un corps.
    fn received_gauges(&mut self, tab: usize, card: &PartCard) {
        let names = gauge_names(self.language, tab);
        let words = body_words(self.language);
        let charge = card.charge.and_then(|c| words.charges.get(c));
        let (x, y, w, pitch) = GAUGES_AT;
        let rows = names.len() + usize::from(charge.is_some());
        self.shop_frame(&LOOK, [x, y, w, pitch * rows as f32 + 9.0], 6.0, false);
        let labels = names.iter().chain(charge.map(|_| &words.charge));
        let wide = labels.map(|l| self.width(l, MID)).fold(0.0, f32::max);
        let column = x + 8.0 + wide + 7.0;
        let seg = (x + w - 8.0 - column) / 10.0 - 1.0;
        for (n, (name, &value)) in names.iter().zip(&card.gauges).enumerate() {
            let y = y + 6.0 + pitch * n as f32;
            self.text(name, x + 8.0, y, MID, CYAN, false);
            self.gauge(column, y + 3.5, value, seg);
        }
        if let Some(charge) = charge {
            let y = y + 6.0 + pitch * names.len() as f32;
            self.text(words.charge, x + 8.0, y, MID, CYAN, false);
            let k = self.size(charge, x + w - 6.0 - column);
            self.text(charge, column, y + 6.0 * (MID - k), k, INK, true);
        }
    }
}

/// Pour les juges : ce qui déborde (le message, le nom, une ligne de la description, une jauge),
/// dans la langue `language`.
#[cfg(test)]
pub(crate) fn received_overflow(
    r: &Received,
    art: &HudArt,
    language: crate::enhancements::Language,
) -> Vec<String> {
    let wide = |s: &str| super::text_size(s, art).0;
    let mut out = Vec::new();
    let mut check = |s: &str, k: f32, room: f32| {
        if wide(s) * k > room {
            out.push(format!("{s:?} : {} > {room}", wide(s) * k));
        }
    };
    check(&r.got, BIG, 150.0);
    check(&r.card.name, BIG, CARD[2] - 33.0 - 18.0 - 6.0);
    // « A OK », en [`MID`] : moins de 32 pixels.
    for line in r.card.description.split('\n') {
        check(line, MID, CARD[2] - 24.0 - 32.0);
    }
    if let (true, ReceivedKind::Part(tab)) = (r.kind.has_gauges(), r.kind) {
        for name in gauge_names(language, tab) {
            // Il reste de quoi dessiner dix crans.
            check(name, MID, GAUGES_AT.2 - 23.0 - 45.0);
        }
    }
    let lines = r.card.description.split('\n').count();
    if lines > 3 {
        out.push(format!("{lines} lignes : {:?}", r.card.description));
    }
    out
}
