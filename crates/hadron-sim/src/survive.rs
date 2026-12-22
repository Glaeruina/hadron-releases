//! La survie (12.5, EXP-073) : la série de combats du donjon du commissariat
//! (`SurvivalBattle`, `UpperLoopB` en demande 6).
//!
//! Image : une file d'attente d'adversaires, tirée au sort une fois à l'entrée. On les bat un
//! par un ; tous les dix combats, un chef coupe la file. On peut s'arrêter entre deux combats
//! et emporter la récompense ; une défaite fait tout perdre.
//!
//! Description et preuves : `docs/re/systems/survie.md`. Ici les seules règles : le tirage, le
//! choix de l'adversaire, le compte des victoires, ce que la série rend. Les noms des
//! adversaires et la table des gains sont lus dans la ROM (`hadron_assets::SurviveTables`).

use crate::Rand;

/// Les adversaires ordinaires de la table de l'ARM9 (`0x020BEBB8`).
pub const FOES: usize = 123;
/// La longueur de la file tirée (`FoeShuffleTableCreate`).
pub const QUEUE: usize = 90;
/// Le plafond des victoires (`BattleSeriesCountWin`) et du record (`SaveGameWordB20MaxSet`).
pub const WINS_MAX: i32 = 999;

/// `FoeShuffleTableCreate` : la file des 90 adversaires, des numéros de 0 à 122, triés.
///
/// Pour le `k`-ième : un tirage entre 0 et `122 − k`, puis la première case libre à partir de
/// là (en revenant à 0 après 122). Le plafond baisse sans que les cases prises soient
/// retirées : les derniers tirages tombent en bas de la table, et la file est presque « les 88
/// premiers, puis deux ou trois plus loin » [CRA][code lu ; CONFIRMÉ EXP-073 : surv_quit].
pub fn draw_queue(rand: &mut Rand) -> [u8; QUEUE] {
    let mut taken = [false; FOES];
    let mut queue = [0u8; QUEUE];
    for (k, slot) in queue.iter_mut().enumerate() {
        let mut n = rand.draw((FOES - k) as u32) as usize;
        while taken[n] {
            n = if n + 1 >= FOES { 0 } else { n + 1 };
        }
        taken[n] = true;
        *slot = n as u8;
    }
    queue.sort_unstable();
    queue
}

/// L'adversaire d'un combat : sa place dans une des deux tables de noms de l'ARM9.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Foe {
    /// Un adversaire ordinaire (table de 123 noms).
    Ordinary(usize),
    /// Un chef (table de 20 noms, deux par dizaine).
    Boss(usize),
}

/// La série en cours (les compteurs de l'état d'`UpperLoopB`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Series {
    /// La file tirée à l'entrée.
    pub queue: [u8; QUEUE],
    /// Les victoires (`+0xD98`, plafonnées à 999).
    pub wins: i32,
    /// Les victoires modulo 100 (`+0xD4C`) : la place dans la file, qui recommence après 100.
    pub wins_mod100: i32,
    /// Une défaite, ou *Quit* à l'écran d'avant-combat (`+0xD48`) : aucune récompense.
    pub defeated: bool,
    /// Un combat perdu (le résultat de la demande, `+8`, passe à 2).
    pub lost: bool,
}

/// Ce que la série rend à la sortie (`UpperLoopShutdownWriteResult`, demande 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// Le résultat rangé dans la variable du script : 2 après un combat perdu, 0 sinon
    /// (l'abandon au palier, *Quit* à l'écran d'avant-combat).
    pub result: i32,
    /// L'argent gagné (centimes), ajouté à la partie.
    pub money: i32,
    /// Les victoires.
    pub wins: i32,
}

impl Series {
    /// L'entrée de la série (`UpperLoopInitFromRequest`, demande 6) : le tirage de la file.
    pub fn new(rand: &mut Rand) -> Self {
        Self {
            queue: draw_queue(rand),
            wins: 0,
            wins_mod100: 0,
            defeated: false,
            lost: false,
        }
    }

    /// `SurviveFoeName` : l'adversaire du prochain combat. Le 10ᵉ, le 20ᵉ… : un des deux chefs
    /// de la dizaine (un tirage à 2) ; sinon le suivant de la file.
    pub fn next_foe(&self, rand: &mut Rand) -> Foe {
        let w = self.wins_mod100;
        if (w + 1) % 10 == 0 {
            Foe::Boss(rand.draw(2) as usize + (w / 10) as usize * 2)
        } else {
            Foe::Ordinary(self.queue[(w - w / 10) as usize] as usize)
        }
    }

    /// La fin d'un combat (`BattleSeriesCountWin`, puis `UpperLoopAfterEndScene`, genre 2) :
    /// une victoire compte et la série continue (vrai) ; toute autre issue la finit en défaite.
    pub fn fight_done(&mut self, won: bool) -> bool {
        if won {
            self.wins = (self.wins + 1).min(WINS_MAX);
            self.wins_mod100 = (self.wins_mod100 + 1) % 100;
        } else {
            self.defeated = true;
            self.lost = true;
        }
        won
    }

    /// *Quit* à l'écran d'avant-combat (`UpperLoopRunReadyScreen`, résultat 3 au mode 2) : la
    /// série finit sans récompense, comme une défaite, mais sans combat perdu.
    pub fn quit(&mut self) {
        self.defeated = true;
    }

    /// La sortie de la série, avec la table des gains de l'ARM9 (`0x020BEAEC`).
    pub fn outcome(&self, rewards: &[i32; 11]) -> Outcome {
        let money = if self.defeated {
            0
        } else {
            reward(rewards, self.wins)
        };
        Outcome {
            result: if self.lost { 2 } else { 0 },
            money,
            wins: self.wins,
        }
    }
}

/// `SeriesWinsMoneyReward` (type 0) : le gain de `wins` victoires, par dizaine ; la dernière
/// case à 100 et plus.
pub fn reward(rewards: &[i32; 11], wins: i32) -> i32 {
    if wins >= 100 {
        rewards[10]
    } else {
        rewards[(wins.max(0) / 10) as usize]
    }
}

/// `SaveGameWordB20MaxSet` : le record de victoires après une série, entre 0 et 999.
pub fn record(old: i32, wins: i32) -> i32 {
    old.max(wins).clamp(0, WINS_MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La table des gains du jeu (centimes), recopiée ici pour les seuls tests.
    const REWARDS: [i32; 11] = [
        0, 1000, 2000, 4000, 8000, 16000, 32000, 64000, 128_000, 256_000, 512_000,
    ];

    #[test]
    fn the_relevé_queue_comes_out() {
        // surv_quit (survive.log) : le générateur à 0xC67CFFA8 à l'entrée du tirage, la file
        // 0 à 87, 96, 109, puis le générateur à 0x1B744452.
        let mut rand = Rand::from_seed(0xC67C_FFA8);
        let queue = draw_queue(&mut rand);
        let mut game: Vec<u8> = (0..88).collect();
        game.extend([96, 109]);
        assert_eq!(queue.to_vec(), game);
        assert_eq!(rand.state(), 0x1B74_4452);
    }

    #[test]
    fn every_tenth_fight_is_a_boss() {
        let mut rand = Rand::from_seed(1);
        let mut s = Series::new(&mut rand);
        let mut ordinary = 0;
        for fight in 0..100 {
            match s.next_foe(&mut rand) {
                Foe::Boss(n) => {
                    assert_eq!(fight % 10, 9, "un chef au 10ᵉ combat de chaque dizaine");
                    assert_eq!(n / 2, fight / 10, "les deux chefs de la dizaine");
                }
                Foe::Ordinary(n) => {
                    assert_eq!(n, s.queue[ordinary] as usize, "la file dans l'ordre");
                    ordinary += 1;
                }
            }
            assert!(s.fight_done(true));
        }
        // Les 90 de la file ont servi ; après 100 victoires elle recommence.
        assert_eq!((ordinary, s.wins, s.wins_mod100), (QUEUE, 100, 0));
        assert_eq!(s.next_foe(&mut rand), Foe::Ordinary(s.queue[0] as usize));
    }

    #[test]
    fn only_a_retreat_pays() {
        let mut rand = Rand::from_seed(1);
        let mut s = Series::new(&mut rand);
        assert_eq!(
            s.outcome(&REWARDS),
            Outcome {
                result: 0,
                money: 0,
                wins: 0
            }
        );
        for _ in 0..25 {
            s.fight_done(true);
        }
        assert_eq!(
            s.outcome(&REWARDS),
            Outcome {
                result: 0,
                money: 2000,
                wins: 25
            }
        );
        assert!(!s.fight_done(false));
        assert_eq!(
            s.outcome(&REWARDS),
            Outcome {
                result: 2,
                money: 0,
                wins: 25
            }
        );
        assert_eq!(
            (
                reward(&REWARDS, 9),
                reward(&REWARDS, 99),
                reward(&REWARDS, 400)
            ),
            (0, 256_000, 512_000)
        );
        assert_eq!(
            (record(30, 25), record(3, 25), record(0, 2000)),
            (30, 25, 999)
        );
    }
}
