//! La navigation de l'IA (Phase 10, sous-étape 10.4, palier 5d) : d'un repère de l'arène à un
//! autre, par les liaisons entre repères.
//!
//! Image : un randonneur qui va de borne en borne. Arrivé à une borne, il regarde celles où un
//! sentier mène et choisit la meilleure (pas de balle qui y arrive, une bonne note, à la bonne
//! distance de l'autre Robo). En route, s'il voit une bombe, un pod ou une balle sur son chemin,
//! ou l'autre Robo devant lui, il renonce et choisit une autre borne ; celle qu'il quitte ou
//! qu'il abandonne ne l'attire plus pendant 100 tours. Après une longue marche, s'il est déjà à
//! un bon endroit, il s'arrête un moment.
//!
//! En vrai : `AiWaypointNavigateStep` (`0x02105E74`), après les menaces et avant le saut, avec
//! `AiArenaPointBlocked` (`0x02106524`) et `AiWaypointScoresStep` (`0x02107A48`) `[CRA][code
//! lu]`. Elle mène les manœuvres 1 (marcher) et 2 (le saut, qui marche aussi) ; la croix vers le
//! point visé est écrite par une autre décision (`AiSteerPadForManeuver`, palier 5e). Le jeu
//! marque aussi chaque repère dans l'arène (`arène + 0x1730`, `+ 0x17B0`) pour un dessin de mise
//! au point (`DrawArena`, quand `arène + 0x1C34` > 0) : pas écrit.

use hadron_fx::{Fx32, Vec3};

use super::combat::{Combat, Fighting};
use super::threats::Glider;
use super::waypoints::MAX_WAYPOINTS;
use super::{Profile, percent};
use crate::Rand;

/// Le trajet balayé vers le point visé fait au moins 20,0.
const MIN_PATH: Fx32 = Fx32::from_raw(0x14000);
/// Un repère quitté ou abandonné est remis à 0 ; il remonte d'un par tour, et ne compte qu'à 100.
const RESTED: i32 = 100;
/// La pause n'est envisagée qu'après 5 repères, et seulement là où la valeur atteint 50.
const PATIENT_HOPS: i32 = 5;
const GOOD_VALUE: i32 = 50;
/// Une menace sur le chemin repousse les examens des menaces de 5 pas de plus que la fiche.
const THREAT_EXTRA_WAIT: i32 = 5;

/// La route du cerveau (`AiBrain + 0x418` à `+0x5B8`), que seule la navigation écrit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Route {
    /// `+0x518` : le repère où la route en est (−1 : aucune encore).
    pub at: i32,
    /// `+0x51C` : le repère choisi au dernier choix.
    pub goal: i32,
    /// `+0x520 + 4i` : le repère qui suit `i` (−1 : aucun ; 0 à la création).
    pub next: [i32; MAX_WAYPOINTS],
    /// `+0x5A4` : les repères choisis depuis la dernière pause.
    pub hops: i32,
    /// `+0x5B0` : le point visé (la place d'un repère).
    pub target: Vec3,
    /// `+0x418 + 4i` : les tours depuis que le repère a été quitté ou abandonné (au plus 100).
    pub rest: [i32; MAX_WAYPOINTS],
    /// `+0x498 + 4i` : la valeur du repère : sa note du mode en cours (entre 0 et 100), 0 tant
    /// qu'il se repose.
    pub values: [i32; MAX_WAYPOINTS],
    /// Le repos remis à 0 sans route (`at` = −1) : le jeu écrit alors la case d'avant `rest`,
    /// `+0x414`, la dernière note du mode 2 (`Survey::scores[2][31]`), que l'esprit efface au
    /// sortir du cerveau `[CRA][code lu ; CONFIRMÉ EXP-068]` (démo 2, tour 60).
    pub score_clobbered: bool,
}

/// `AiBrainsCreate` : route vide, 0 dans `next`, repères reposés.
impl Default for Route {
    fn default() -> Self {
        Self {
            at: -1,
            goal: -1,
            next: [0; MAX_WAYPOINTS],
            hops: 0,
            target: Vec3::ZERO,
            rest: [RESTED; MAX_WAYPOINTS],
            values: [RESTED; MAX_WAYPOINTS],
            score_clobbered: false,
        }
    }
}

impl Route {
    /// Le repère `at` remis au repos 0 ; sans route (−1), la note voisine écrasée.
    fn clear_rest(&mut self, at: i32) {
        match index(at) {
            Some(i) => self.rest[i] = 0,
            None => self.score_clobbered = true,
        }
    }
}

/// Un repère candidat : son numéro, les pas avant qu'une balle en vol l'atteigne, sa valeur, et
/// l'écart entre la distance de l'autre Robo à lui et la distance idéale du profil.
#[derive(Clone, Copy, Debug)]
struct Candidate {
    index: usize,
    bullets: i32,
    value: i32,
    gap: i32,
}

impl Candidate {
    /// Meilleur que `best` : d'abord les balles (aucune, −1 ou −2, vaut mieux que toutes ; sinon,
    /// plus tard vaut mieux), puis la valeur la plus haute, puis l'écart le plus petit ; à
    /// égalité, le premier trouvé reste.
    fn beats(self, best: Self) -> bool {
        let (c, b) = (self.bullets, best.bullets);
        if (c >= 0 && b >= 0 && c > b) || (c < 0 && b >= 0) {
            return true;
        }
        let tie = (c >= 0 && b >= 0 && c == b) || (c < 0 && b < 0);
        tie && (self.value > best.value || (self.value == best.value && self.gap < best.gap))
    }
}

/// Le numéro d'un repère, s'il en désigne un.
fn index(i: i32) -> Option<usize> {
    usize::try_from(i).ok().filter(|&i| i < MAX_WAYPOINTS)
}

impl Combat {
    /// `AiWaypointNavigateStep` : un tour de marche de repère en repère.
    pub(super) fn navigate(&mut self, profile: &Profile, view: &Fighting, rand: &mut Rand) {
        let survey = view.survey;
        let mut replan = false;
        // Hors manœuvre : la pause se décompte (et rien d'autre ce tour-là) ; sinon, dès que
        // tous les repères ont été examinés, la marche commence.
        if self.maneuver == 0 {
            if self.maneuver_left > 0 {
                self.maneuver_left -= 1;
                return;
            }
            if survey.nearest != -1 && survey.scan_done {
                self.maneuver = 1;
                replan = true;
            }
        }
        // Une route pas encore partie (`at` = −1) : le jeu lit et écrit alors, sans le
        // vérifier, le mot d'avant chaque tableau du cerveau : `goal` pour `next`,
        // `escape_point.z` pour `bullet_steps`, `blocked[31]` pour `foe_on_path`, la dernière
        // note du mode 2 pour `rest` `[CRA][code lu ; CONFIRMÉ EXP-068]` (démo 2, tour 60 : la
        // route abandonnée sur le `z` positif du nouveau repère d'évasion).
        // Arrivé au repère de la route (c'est le plus proche) : on passe au suivant, si le
        // chemin jusqu'à lui est libre ; s'il n'y en a pas, on choisit.
        if !replan && self.walking() && self.route.at == survey.nearest {
            let at = self.route.at;
            let next = index(at).map_or(self.route.goal, |i| self.route.next[i]);
            if next < 0 {
                replan = true;
            } else if !point_blocked(view, next) {
                self.route.clear_rest(at);
                self.route.at = next;
                self.route.target = view.waypoints.points[next as usize];
            }
        }
        // Une bombe ou un pod sur le chemin du point visé (sauf si une menace pèse déjà sur lui).
        if !replan && self.walking() && !self.threats.pod && !self.threats.bomb {
            replan |= self.threat_on_path(profile, view, rand);
        }
        // Une balle en vol atteindrait le repère (et plus tôt qu'elle ne nous atteint ici).
        if !replan && self.walking() {
            let at = self.route.at;
            let there = index(at).map_or(survey.escape_point.z.raw(), |i| survey.bullet_steps[i]);
            let here = self.bullet_hit_steps;
            if there > 0 && (here < 0 || (here >= 1 && there < here)) {
                self.route.clear_rest(at);
                replan = true;
            }
        }
        // L'autre Robo est sur le chemin du repère.
        if !replan
            && self.walking()
            && index(self.route.at)
                .map_or(survey.blocked[MAX_WAYPOINTS - 1], |i| survey.foe_on_path[i])
        {
            self.route.clear_rest(self.route.at);
            replan = true;
        }
        let soul = self.senses.soul_situation.clamp(0, 2) as usize;
        self.rest_and_value(view, soul);
        if replan {
            self.choose(profile, view, soul);
        }
    }

    /// Les manœuvres que la navigation mène : 1 (marcher) et 2 (le saut).
    fn walking(&self) -> bool {
        matches!(self.maneuver, 1 | 2)
    }

    /// Les menaces sur le chemin : le Robo glisse vers le point visé à sa vitesse maximale,
    /// pendant la durée du trajet (au moins 20,0), contre les pods puis les bombes des deux Robos,
    /// chaque examen seulement si son délai est écoulé. Une rencontre repousse les deux examens ;
    /// avec les siennes, il renonce toujours ; avec celles de l'autre, au hasard (la plus grande
    /// des chances « esquiver un pod » et « esquiver une bombe » des rencontres). Vrai : renoncer.
    fn threat_on_path(&mut self, profile: &Profile, view: &Fighting, rand: &mut Rand) -> bool {
        let start = view.here.center;
        let to = self.route.target - start;
        let distance = to.length().max(MIN_PATH);
        let max_speed = view.mover_params.walk.max_speed;
        let velocity = if to.is_nonzero() {
            to.normalize().scale(max_speed)
        } else {
            to
        };
        let glider = Glider::new(view.here, velocity, distance.div(max_speed).raw());
        let [mine, theirs] = view.arms;
        let mut chance = 0;
        let mut pods = [false; 2];
        if self.threats.pod_cooldown < 1 {
            pods = [mine, theirs].map(|a| glider.meets_pod(a).is_some());
            if pods.contains(&true) && profile.react_percent[3] > 0 {
                chance = profile.react_percent[3];
            }
        }
        let mut bombs = [false; 2];
        if self.threats.bomb_cooldown < 1 {
            bombs = [mine, theirs].map(|a| glider.meets_bomb(a).is_some());
            if bombs.contains(&true) {
                chance = chance.max(profile.react_percent[2]);
            }
        }
        if !pods.contains(&true) && !bombs.contains(&true) {
            return false;
        }
        let wait = profile.threat_scan_steps + THREAT_EXTRA_WAIT;
        (self.threats.pod_cooldown, self.threats.bomb_cooldown) = (wait, wait);
        // Les siennes d'abord : le dé n'est lancé que pour celles de l'autre.
        if pods[0] || bombs[0] || percent(rand, chance) {
            self.route.clear_rest(self.route.at);
            return true;
        }
        false
    }

    /// `AiWaypointScoresStep` : chaque repère se repose d'un tour de plus ; sa valeur est sa
    /// note du mode en cours (bornée à 0..100) s'il est reposé, 0 sinon.
    fn rest_and_value(&mut self, view: &Fighting, soul: usize) {
        for i in 0..view.waypoints.len().min(MAX_WAYPOINTS) {
            let rest = &mut self.route.rest[i];
            *rest = (*rest + 1).min(RESTED);
            self.route.values[i] = if *rest < RESTED {
                0
            } else {
                view.survey.scores[soul][i].clamp(0, 100)
            };
        }
    }

    /// Le choix du repère suivant, depuis le plus proche, parmi ceux qu'une liaison libre relie
    /// à lui ([`Candidate::beats`]). On y va, sauf après 5 repères ou plus quand celui où l'on
    /// est vaut au moins 50 et autant que le meilleur : alors la pause du profil (s'il en a une).
    ///
    /// Sans repère proche (−1), le jeu lirait hors des tableaux ; ici, rien n'est choisi. Sans
    /// effet : le relevé, fait avant chaque pensée, prend le plus proche des repères libres, et
    /// chaque arène de combat en a au moins 11 (test `content::every_arena_has_waypoints`) ; il
    /// faudrait qu'ils soient tous bloqués au même tour, ce qu'aucun film des juges de l'IA ne
    /// montre `[CRA][hypothèse vérifiée EXP-062]`.
    fn choose(&mut self, profile: &Profile, view: &Fighting, soul: usize) {
        let survey = view.survey;
        let Some(from) = index(survey.nearest) else {
            return;
        };
        let ideal = profile.waypoint_score[soul][1];
        let mut best: Option<Candidate> = None;
        for j in 0..view.waypoints.len().min(MAX_WAYPOINTS) {
            if !view.waypoints.links[from][j] {
                continue;
            }
            let candidate = Candidate {
                index: j,
                bullets: survey.bullet_steps[j],
                value: self.route.values[j],
                gap: view.other_survey.distances[j]
                    .raw()
                    .wrapping_sub(ideal)
                    .wrapping_abs(),
            };
            if best.is_none_or(|b| candidate.beats(b)) {
                best = Some(candidate);
            }
        }
        let Some(best) = best else {
            return;
        };
        let here = self.route.values[from];
        let pause = profile.waypoint_pause[soul];
        if self.route.hops < PATIENT_HOPS || here < best.value || here < GOOD_VALUE || pause < 1 {
            let route = &mut self.route;
            route.at = from as i32;
            route.goal = best.index as i32;
            route.next = [-1; MAX_WAYPOINTS];
            route.next[from] = best.index as i32;
            route.hops += 1;
            route.target = view.waypoints.points[from];
            self.maneuver_left = 0;
        } else {
            self.maneuver = 0;
            self.maneuver_left = pause;
            self.route.hops = 0;
        }
    }
}

/// `AiArenaPointBlocked` : un rayon du centre de sa bulle vers le repère `n`, monté d'autant
/// que ce centre au-dessus de ses pieds, touche-t-il le décor ?
fn point_blocked(view: &Fighting, n: i32) -> bool {
    let Some(&point) = index(n).and_then(|n| view.waypoints.points.get(n)) else {
        return false;
    };
    let center = view.bubble_center;
    let lift = center.y - view.me.mover.walker.position.y;
    let to = Vec3::new(point.x, point.y + lift, point.z);
    view.world.cast_ray(center, to).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(bullets: i32, value: i32, gap: i32) -> Candidate {
        Candidate {
            index: 0,
            bullets,
            value,
            gap,
        }
    }

    #[test]
    fn candidates_rank_by_bullets_then_value_then_gap() {
        let best = candidate(5, 50, 100);
        assert!(candidate(-1, 0, 999).beats(best), "aucune balle bat tout");
        assert!(candidate(8, 0, 999).beats(best), "balle plus tardive");
        assert!(!candidate(3, 100, 0).beats(best), "balle plus tôt");
        assert!(
            candidate(5, 60, 999).beats(best),
            "même balle, meilleure valeur"
        );
        assert!(
            candidate(5, 50, 99).beats(best),
            "même valeur, plus petit écart"
        );
        assert!(
            !candidate(5, 50, 100).beats(best),
            "égalité : le premier reste"
        );
        assert!(
            candidate(-2, 1, 0).beats(candidate(-1, 0, 0)),
            "−1 et −2 à égalité"
        );
    }
}
