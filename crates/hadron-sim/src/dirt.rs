//! La saleté des pièces et ses effets (H-021, EXP-007 ; fusion : EXP-032). Écrite à partir du
//! code lu (programme principal `0x02049C58..0x0204A058`, `0x0204922C`, `0x0204955C` ;
//! overlay 2 `0x020F4328`, `0x020E4EC4..0x020E4F9C`, `0x02101804` ; rien de copié) et du
//! relevé `tools/bizhawk-lua/soul_real.lua`.
//!
//! Image : chaque pièce a un **compteur de boue**. Des paliers transforment le compteur en
//! **niveau** (1 = propre). Plus le niveau est haut, plus la pièce est faible : le pistolet,
//! la bombe et le pod frappent moins fort, le corps encaisse plus, les jambes vont moins vite.
//! La fin d'une Fusion pure **éclabousse** toutes les pièces (niveau 4), puis la boue est
//! **rincée** petit à petit jusqu'à la photo prise juste avant.
//!
//! Les compteurs vivent dans la sauvegarde (programme principal, `0x020CB…` pour le joueur) ;
//! le Robo en combat garde leurs adresses en `S + 0x330..0x340` et la photo en `S + 0x344`.

/// Le pas du rinçage (500 par compteur et par pas, `0x0204922C`) `[CRA][CONFIRMÉ EXP-032]`.
pub const RINSE_STEP: u16 = 500;

/// De combien de niveaux la fin d'une fusion salit chaque compteur (`0x020E4FAC(…, 0, 4, 1)`)
/// `[CRA][CONFIRMÉ EXP-032]`.
pub const FUSION_SOIL_LEVELS: i8 = 4;

/// Le niveau le plus haut que la salissure peut atteindre en montant (`0x02049E08`)
/// `[CRA]` code lu ; niveau 4 vu au relevé 2 d'EXP-032.
const SOIL_CAP_LEVEL: i32 = 4;

/// La saleté qu'un pas ajoute aux pièces, par pièce visée (les appels de `SoilRobo`,
/// `0x020E4FAC`, genre 0 à 5, additionnés) `[CRA][code lu ; CONFIRMÉ EXP-062]`. Chaque ajout est
/// plafonné de la même façon ([`Dirt::add`]) : l'ordre des ajouts d'un pas ne change rien, d'où
/// les sommes.
///
/// Image : la boue que le Robo ramasse en se battant. Tirer salit le pistolet, lancer salit la
/// bombe ou le pod, un airdash salit les jambes, et chaque coup reçu salit tout, de ses PV
/// perdus.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Soiling {
    /// Genre 0 : toutes les pièces (les PV perdus d'un coup ; 3 600 au départ d'un DOWN de lave).
    pub all: i32,
    /// Genre 1 : les sept compteurs du corps (attaque chargée en l'air).
    pub body: i32,
    /// Genres 2, 3, 4 : le pistolet (un tir qui part), la bombe (une salve finie), le pod (un
    /// lancer).
    pub gun: i32,
    pub bomb: i32,
    pub pod: i32,
    /// Genre 5 : les deux compteurs des jambes (un airdash qui part).
    pub legs: i32,
}

impl Soiling {
    /// Rien n'a été sali.
    pub fn is_empty(&self) -> bool {
        *self == Soiling::default()
    }
}

/// Un ajout plafonné (`DirtCapAdd`, `0x02049EDC`) : jamais sous 0 ; un compteur sous le plafond
/// (`cmn001 + 0x678`, le palier du niveau 5) ne le dépasse pas (il s'arrête juste dessous) ; un
/// compteur déjà au plafond ou au-dessus (sauvegarde) ne monte plus.
fn cap_add(counter: u16, amount: i32, cap: u32) -> u16 {
    let (counter, cap) = (i32::from(counter), cap as i32);
    let mut new = (counter + amount).max(0);
    if counter < cap {
        new = new.min(cap - 1);
    } else if new > counter {
        new = counter;
    }
    new as u16
}

/// Les règles de la saleté, tirées de `cmn001` (`hadron_assets`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DirtRules {
    /// `+0x66C..0x680` : à partir de `thresholds[i]`, le niveau vaut `i + 2`.
    pub thresholds: [u32; 6],
    /// `+0x690` : corps (défense ; `512 −` valeur pour l'attaque chargée), par niveau − 1.
    pub body: [i16; 7],
    /// `+0x69E`, `+0x6AC`, `+0x6BA` : pistolet, bombe, pod, par niveau − 1.
    pub gun: [i16; 7],
    pub bomb: [i16; 7],
    pub pod: [i16; 7],
    /// `+0x6C8`, `+0x6D6`, `+0x6E4` : jambes : vitesse maximale, `S + 0x3A1C`, vitesse de
    /// l'airdash (`0x020F4328` → `0x020F9F58`) `[CRA][CONFIRMÉ EXP-032]`.
    pub legs: [[i16; 7]; 3],
    /// `+0x68C` : le pas de la saleté transmise au contact de deux Robos ([`Dirt::spread`]).
    pub contact_step: u32,
}

impl DirtRules {
    /// Le niveau (1 à 7) d'un compteur (`0x02049F38`) : 1, plus 1 par palier atteint.
    pub fn level(&self, counter: u16) -> i8 {
        let counter = u32::from(counter);
        // Du palier le plus haut au plus bas : le premier atteint donne le niveau.
        for (i, threshold) in self.thresholds.iter().enumerate().rev() {
            if counter >= *threshold {
                return i as i8 + 2;
            }
        }
        1
    }

    /// Le compteur le plus bas d'un niveau (`0x02049FBC`) : 0 pour les niveaux 1 et moins.
    pub fn floor(&self, level: i32) -> u32 {
        match level {
            2..=7 => self.thresholds[level as usize - 2],
            _ => 0,
        }
    }

    /// Un compteur sali de `levels` niveaux (`0x02049E70`) : on garde ce qui dépasse le palier
    /// de son niveau, on change de niveau (plafonné à 4 en montant), et on remet le reste
    /// au-dessus du nouveau palier, sans atteindre le palier du niveau 5.
    fn soil_counter(&self, counter: u16, levels: i8) -> u16 {
        let level = i32::from(self.level(counter));
        // Ce qui dépasse le palier du niveau actuel.
        let rest = i32::from(counter) - self.floor(level) as i32;
        // Le nouveau niveau (`0x02049E08`).
        let raised = level + i32::from(levels);
        let new_level = if level <= SOIL_CAP_LEVEL {
            raised.clamp(1, SOIL_CAP_LEVEL)
        } else {
            // Déjà au-dessus de 4 : on peut descendre, jamais monter.
            raised.max(1).min(level)
        };
        // Le nouveau compteur (`0x02049EDC`) : palier du nouveau niveau + reste.
        let base = self.floor(new_level) as i32;
        let cap = self.thresholds[3] as i32;
        let mut counter = (base + rest).max(0);
        if base < cap {
            counter = counter.min(cap - 1);
        } else {
            counter = counter.min(base);
        }
        counter as u16
    }

    /// Les trois facteurs 8.8 des jambes (`0x020F4328`) : vitesse maximale, `S + 0x3A1C`,
    /// vitesse de l'airdash, au niveau des jambes.
    pub fn leg_factors(&self, legs: &LegsDirt) -> [u16; 3] {
        let i = index(legs.level);
        self.legs.map(|row| row[i] as u16)
    }
}

/// L'indice d'un niveau dans les tables (niveau − 1).
fn index(level: i8) -> usize {
    (i32::from(level) - 1) as usize
}

/// Une pièce à un compteur : pistolet, bombe ou pod (2 demi-mots : compteur, puis le niveau
/// en `+2`, recopié en `+3`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PartDirt {
    pub counter: u16,
    pub level: i8,
}

/// Les jambes : deux compteurs (`+0`, `+2`), leurs niveaux (`+4`, `+5`), et le niveau de la
/// paire (`+6`) = la moyenne entière des deux.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct LegsDirt {
    pub counters: [u16; 2],
    pub levels: [i8; 2],
    pub level: i8,
}

/// Le corps : un genre (`+0`), sept compteurs (`+2..+0xE`), leurs niveaux (`+0x10..+0x16`) et
/// le niveau du corps (`+0x17`) = la moyenne entière des sept.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BodyDirt {
    /// Genre 1 : le 1ᵉʳ compteur suit le 2ᵉ ; genre 2 : les 6ᵉ et 7ᵉ suivent le 5ᵉ
    /// (`0x02049D14`) `[CRA]` code lu ; genre 0 seul vu (`SP_07`).
    pub kind: i8,
    pub counters: [u16; 7],
    pub levels: [i8; 7],
    pub level: i8,
}

/// La saleté de toutes les pièces d'un Robo.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Dirt {
    pub body: BodyDirt,
    pub gun: PartDirt,
    pub bomb: PartDirt,
    pub pod: PartDirt,
    pub legs: LegsDirt,
}

impl Dirt {
    /// Des pièces propres : compteurs à 0, niveaux à 1.
    pub fn clean(rules: &DirtRules) -> Self {
        let mut dirt = Dirt::default();
        dirt.refresh(rules);
        dirt
    }

    /// Recalcule tous les niveaux depuis les compteurs (`0x02049D14`, `0x02049CA8`…,
    /// `0x02049C58`).
    pub fn refresh(&mut self, rules: &DirtRules) {
        let body = &mut self.body;
        match body.kind {
            1 => body.counters[0] = body.counters[1],
            2 => {
                body.counters[5] = body.counters[4];
                body.counters[6] = body.counters[4];
            }
            _ => {}
        }
        body.levels = body.counters.map(|c| rules.level(c));
        let sum: i32 = body.levels.iter().map(|&l| i32::from(l)).sum();
        body.level = (sum / 7) as i8;
        for part in [&mut self.gun, &mut self.bomb, &mut self.pod] {
            part.level = rules.level(part.counter);
        }
        let legs = &mut self.legs;
        legs.levels = legs.counters.map(|c| rules.level(c));
        legs.level = ((i32::from(legs.levels[0]) + i32::from(legs.levels[1])) / 2) as i8;
    }

    /// La saleté d'un pas ([`Soiling`]), compteur par compteur (`DirtFunc02049888` : genres 0 à
    /// 5), puis les niveaux de toutes les pièces recalculés.
    pub fn add(&mut self, rules: &DirtRules, soiling: &Soiling) {
        let cap = rules.thresholds[3];
        let s = soiling;
        let amounts = [
            [s.all + s.body; 7].as_slice(),
            &[s.all + s.gun, s.all + s.bomb, s.all + s.pod],
            &[s.all + s.legs; 2],
        ]
        .concat();
        for (counter, amount) in self.counters_mut().into_iter().zip(amounts) {
            *counter = cap_add(*counter, amount, cap);
        }
        self.refresh(rules);
    }

    /// Salit chaque compteur de `levels` niveaux, puis recalcule les niveaux (`0x0204955C`,
    /// genre 0 : toutes les pièces).
    pub fn soil(&mut self, rules: &DirtRules, levels: i8) {
        for counter in self.counters_mut() {
            *counter = rules.soil_counter(*counter, levels);
        }
        self.refresh(rules);
    }

    /// Rapproche chaque compteur de celui de `before` (la photo d'avant la fusion), de
    /// [`RINSE_STEP`] au plus, puis recalcule les niveaux (`0x0204922C`). Rend `true` si au
    /// moins un compteur était au-dessus de sa photo.
    pub fn rinse_toward(&mut self, before: &Dirt, rules: &DirtRules) -> bool {
        let targets = before.counters();
        let mut moved = false;
        for (counter, target) in self.counters_mut().into_iter().zip(targets) {
            // `0x020493B8` : seulement s'il est au-dessus.
            if *counter > target {
                *counter = counter.saturating_sub(RINSE_STEP).max(target);
                moved = true;
            }
        }
        self.refresh(rules);
        moved
    }

    /// Deux Robos qui se touchent se passent leur saleté (`RoboContact`, `0x020493E8`, appelé
    /// par `PushRobos`) `[CRA][code lu ; CONFIRMÉ EXP-073 : mis_combo, sonde soil_probe.lua]`.
    ///
    /// Image : deux mécanos qui se serrent la main. Pour chacun des 12 compteurs, pris deux à
    /// deux (`DirtContactSpread`), le plus propre monte vers le plus sale : de `contact_step`
    /// (50) si l'écart atteint ce pas, sinon jusqu'à l'égaler. Le plus sale ne bouge pas.
    /// Puis les niveaux des deux Robos sont recalculés.
    pub fn spread(&mut self, other: &mut Dirt, rules: &DirtRules) {
        let step = rules.contact_step as i32;
        let meet = |a: &mut u16, b: &mut u16| {
            let (low, high) = if *b < *a { (b, *a) } else { (a, *b) };
            let gap = i32::from(high) - i32::from(*low);
            // Le jeu ajoute le pas en 16 bits, sans plafond.
            *low = if gap < step {
                high
            } else {
                low.wrapping_add(step as u16)
            };
        };
        for (a, b) in self.body.counters.iter_mut().zip(&mut other.body.counters) {
            meet(a, b);
        }
        meet(&mut self.gun.counter, &mut other.gun.counter);
        meet(&mut self.bomb.counter, &mut other.bomb.counter);
        meet(&mut self.pod.counter, &mut other.pod.counter);
        for (a, b) in self.legs.counters.iter_mut().zip(&mut other.legs.counters) {
            meet(a, b);
        }
        self.refresh(rules);
        other.refresh(rules);
    }

    /// Les 12 compteurs dans l'ordre du jeu : corps (7), pistolet, bombe, pod, jambes (2).
    pub fn counters(&self) -> [u16; 12] {
        let b = self.body.counters;
        let l = self.legs.counters;
        [
            b[0],
            b[1],
            b[2],
            b[3],
            b[4],
            b[5],
            b[6],
            self.gun.counter,
            self.bomb.counter,
            self.pod.counter,
            l[0],
            l[1],
        ]
    }

    /// Les mêmes, à modifier.
    fn counters_mut(&mut self) -> [&mut u16; 12] {
        let [b0, b1, b2, b3, b4, b5, b6] = &mut self.body.counters;
        let [l0, l1] = &mut self.legs.counters;
        [
            b0,
            b1,
            b2,
            b3,
            b4,
            b5,
            b6,
            &mut self.gun.counter,
            &mut self.bomb.counter,
            &mut self.pod.counter,
            l0,
            l1,
        ]
    }
}

/// Les valeurs de la fiche `body` que les multiplicateurs reprennent (lues signées, `ldrsh`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BodyStats {
    /// `+0x186` : défense.
    pub defense: i16,
    /// `+0x198`, `+0x19A`, `+0x19C` : puissance au pistolet, à la bombe, au pod.
    pub power: [i16; 3],
    /// `+0x274` : dégâts de l'attaque chargée.
    pub damage: i16,
}

/// Les facteurs 8.8 de `cmn001` (`+0x08..0x2F`), chacun en 4 colonnes : le jeu lit la colonne
/// `mode + 1` (1 = combat normal, 2 = Fusion pure).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ModeFactors {
    pub defense: [u16; 4],
    pub power: [[u16; 4]; 3],
    pub extra: [u16; 4],
}

/// Les cinq multiplicateurs d'un Robo (`objet + 0x79C..0x7A4`, `objet = S + 0x304`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Multipliers {
    /// `+0x79C` : attaque au pistolet.
    pub gun: u16,
    /// `+0x79E` : attaque à la bombe.
    pub bomb: u16,
    /// `+0x7A0` : attaque au pod.
    pub pod: u16,
    /// `+0x7A2` : dégâts de l'attaque chargée.
    pub charge: u16,
    /// `+0x7A4` : coefficient des coups reçus (plus grand = plus de dégâts subis).
    pub defense: u16,
}

/// `((valeur × saleté) >> 8 × facteur) >> 8`, rangé sur 16 bits (`0x020E4EC4` et sœurs :
/// décalages sans signe).
fn soiled(value: i16, dirt: i16, factor: u16) -> u16 {
    let dirty = (i32::from(value).wrapping_mul(i32::from(dirt)) as u32) >> 8;
    (dirty.wrapping_mul(u32::from(factor)) >> 8) as u16
}

/// `(valeur × facteur) >> 8`, rangé sur 16 bits (`0x02101804` : décalage signé).
fn scaled(value: i16, factor: u16) -> u16 {
    (i32::from(value).wrapping_mul(i32::from(factor)) >> 8) as u16
}

impl Multipliers {
    /// En combat normal, avec la saleté (`0x020F4328`, colonne 1), chaque pas où la jauge est
    /// au repos. Au-delà du niveau 4, le corps prend l'effet du niveau 4.
    pub fn dirty(stats: &BodyStats, factors: &ModeFactors, rules: &DirtRules, dirt: &Dirt) -> Self {
        let body_level = dirt.body.level.min(4);
        let body = rules.body[index(body_level)];
        Multipliers {
            gun: soiled(
                stats.power[0],
                rules.gun[index(dirt.gun.level)],
                factors.power[0][1],
            ),
            bomb: soiled(
                stats.power[1],
                rules.bomb[index(dirt.bomb.level)],
                factors.power[1][1],
            ),
            pod: soiled(
                stats.power[2],
                rules.pod[index(dirt.pod.level)],
                factors.power[2][1],
            ),
            charge: soiled(stats.damage, 512 - body, factors.extra[1]),
            defense: soiled(stats.defense, body, factors.defense[1]),
        }
    }

    /// Selon le mode, sans saleté (`0x02101804`, colonne `mode + 1`) : au départ, à chaque pas
    /// de fusion (mode 1) et au pas qui la finit (mode 0).
    pub fn of_mode(stats: &BodyStats, factors: &ModeFactors, mode: u16) -> Self {
        let col = usize::from(mode) + 1;
        Multipliers {
            gun: scaled(stats.power[0], factors.power[0][col]),
            bomb: scaled(stats.power[1], factors.power[1][col]),
            pod: scaled(stats.power[2], factors.power[2][col]),
            charge: scaled(stats.damage, factors.extra[col]),
            defense: scaled(stats.defense, factors.defense[col]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les paliers d'EXP-007 (les tables d'effets ne servent pas ici).
    fn rules() -> DirtRules {
        DirtRules {
            thresholds: [3600, 7500, 15000, 33000, 34000, 40000],
            ..DirtRules::default()
        }
    }

    /// Le contact (sonde `soil_probe.lua`, `mis_combo`) : notre corps propre (0) contre le
    /// sien à 30 puis à 60 : il l'égale (écart sous le pas de 50) ; son pistolet (0) monte de
    /// 50 vers le nôtre (3 502) ; le plus sale ne bouge pas.
    #[test]
    fn contact_spreads_dirt_toward_the_dirtier() {
        let r = DirtRules {
            contact_step: 50,
            ..rules()
        };
        let (mut ours, mut theirs) = (Dirt::clean(&r), Dirt::clean(&r));
        ours.gun.counter = 3502;
        theirs.body.counters = [30; 7];
        ours.spread(&mut theirs, &r);
        assert_eq!(
            (ours.body.counters, theirs.body.counters),
            ([30; 7], [30; 7])
        );
        assert_eq!((ours.gun.counter, theirs.gun.counter), (3502, 50));
        theirs.body.counters = [200; 7];
        ours.spread(&mut theirs, &r);
        assert_eq!((ours.body.counters[0], theirs.gun.counter), (80, 100));
    }

    #[test]
    fn soiling_adds_per_part_and_stops_under_the_cap() {
        let r = rules();
        let mut dirt = Dirt::clean(&r);
        dirt.body.counters[0] = 32_990;
        let soiling = Soiling {
            all: 3_600,
            gun: 11,
            ..Soiling::default()
        };
        dirt.add(&r, &soiling);
        // Toutes les pièces prennent 3 600 (niveau 2), le pistolet 11 de plus ; le compteur
        // presque plein s'arrête sous le plafond (33 000 − 1).
        assert_eq!(dirt.body.counters[0], 32_999);
        assert_eq!((dirt.body.counters[1], dirt.gun.counter), (3_600, 3_611));
        assert_eq!((dirt.legs.counters, dirt.legs.level), ([3_600; 2], 2));
        // Au plafond ou au-dessus (sauvegarde) : il ne monte plus, sans redescendre.
        assert_eq!(cap_add(33_500, 100, 33_000), 33_500);
    }

    #[test]
    fn levels_follow_the_thresholds() {
        let r = rules();
        assert_eq!(r.level(3275), 1);
        assert_eq!(r.level(3600), 2);
        assert_eq!(r.level(14999), 3);
        assert_eq!(r.level(15000), 4);
        assert_eq!(r.level(40000), 7);
    }

    #[test]
    fn soiling_keeps_the_rest_above_the_new_floor() {
        let r = rules();
        // Relevé 2 : niveau 1, reste 3 275 → niveau 4 (15 000) + 3 275.
        assert_eq!(r.soil_counter(3275, 4), 18275);
        // Niveau 2 (palier 3 600), reste 1 400 → 16 400, et non 5 000 + 15 000.
        assert_eq!(r.soil_counter(5000, 4), 16400);
        // Déjà au niveau 4 : le niveau ne change pas, le compteur non plus.
        assert_eq!(r.soil_counter(20000, 4), 20000);
        // Reste trop grand : plafonné sous le palier du niveau 5.
        assert_eq!(r.soil_counter(14999, 4), 22499);
    }

    #[test]
    fn rinsing_stops_at_the_snapshot() {
        let r = rules();
        let before = Dirt::default();
        let mut dirt = Dirt {
            gun: PartDirt {
                counter: 700,
                level: 1,
            },
            ..Dirt::default()
        };
        assert!(dirt.rinse_toward(&before, &r));
        assert_eq!(dirt.gun.counter, 200);
        assert!(dirt.rinse_toward(&before, &r));
        assert_eq!(dirt.gun.counter, 0);
        assert!(!dirt.rinse_toward(&before, &r));
    }
}
