//! L'état de la carte relevé (12.4, EXP-073 ; d'abord `map_walk`, EXP-065) : le directeur
//! entier (`director.bin`, `map_dump.lua`) et le carnet de la carte (`map_film.lua`), lus pour
//! repartir d'une photo prise en pleine carte. Partagé par les tests de `hadron-assets` et du
//! client.

use std::collections::HashMap;
use std::sync::Arc;

use hadron_assets::load_chibi_tracks;
use hadron_rom::Rom;
use hadron_sim::adventure::{Actor, Chibi, Field, IconFade, Menu, Pad, Route, RouteStep, Track};

use super::hex;

/// Un mot de 32 bits du directeur relevé.
pub(crate) fn word(d: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(d[at..at + 4].try_into().expect("4 octets"))
}

/// Les personnages tels que le jeu les range (`AdvActor`, 0x1F0 octets en `D + 0x4C88`).
pub(crate) fn actors(d: &[u8]) -> Vec<Actor> {
    (0..usize::from(d[0x2D1]))
        .map(|n| {
            let a = 0x4C88 + n * 0x1F0;
            let b = |o: usize| d[a + o];
            let w = |o: usize| word(d, a + o);
            Actor {
                index: b(0x62),
                present: b(0x61) != 0,
                has_sprite: w(0x1D8) != 0,
                free: b(0x63),
                to_target: b(0x64),
                solid: b(0x65) != 0,
                x: w(0x68),
                y: w(0x6C),
                vel_x: w(0x70),
                vel_y: w(0x74),
                walk_speed: w(0x88),
                facing: w(0x8C),
                prev_facing: w(0x90),
                move_bits: b(0x9A),
                facing_plus1: b(0x9B) as i8,
                blocked_mark: b(0x9C),
                rect: usize::try_from(w(0xA0)).expect("boîte"),
                push_ready: b(0xA8) != 0,
                pushable: b(0xA9) != 0,
                move_order: w(0xAC),
                leader: b(0x84),
                follower: b(0x85),
                portrait_side: b(0x60),
                seen: b(0xDB) != 0,
                mode: b(0xD8),
                unstick: b(0xDD) != 0,
                anim_held: w(0x1EC) != 0,
                trail: std::array::from_fn(|k| w(0xB0 + 4 * k)),
                anim_changed: false,
                talk_turn: b(0x99),
                // Le trajet imposé (`+0xE8`, pas de 0x18 octets : `+1` orientation, `+4` et `+8`
                // la case, `+0xC` la vitesse ; `AdvActorRouteAddMove`, EXP-072).
                route: Route {
                    steps: (0..usize::from(b(0xDA)))
                        .map(|k| {
                            let at = 0xE8 + k * 0x18;
                            RouteStep {
                                x: w(at + 4),
                                y: w(at + 8),
                                facing: i32::from(b(at + 1)),
                                speed: if b(at) == 0x28 { 0 } else { w(at + 0xC) },
                                turn: (b(at) == 0x28).then(|| {
                                    i32::from(i16::from_le_bytes([b(at + 0x10), b(at + 0x11)]))
                                }),
                                toward: usize::try_from(w(at + 0x14)).unwrap_or(0),
                            }
                        })
                        .collect(),
                    step: usize::from(b(0xD9)),
                    forced_facing: w(0x94),
                    forced: b(0x98) != 0,
                    passed: b(0xDC) != 0,
                    wait: i32::from(i16::from_le_bytes([b(0xDE), b(0xDF)])),
                },
                name: {
                    let raw = &d[a + 4..a + 0x14];
                    let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
                    String::from_utf8_lossy(&raw[..end]).into_owned()
                },
                target: [w(0x78), w(0x7C)],
                chibi_mask: w(0x1DC) as u32,
                // `+0x1E0` garde l'adresse de la commande : seule sa présence se compare
                // (`(0, 0, 0)`, voir `map_arrive`).
                deferred_anim: (w(0x1E0) != 0).then_some((0, 0, 0)),
                arrived: w(0x80) != 0,
            }
        })
        .collect()
}

/// Un tour du carnet : image, état du directeur, croix lue, joueur, caméra, générateur, et
/// l'animation de chaque chibi chargé (n°, séquence `+8`, séquence du lecteur, page, temps,
/// vitesse, allumé).
pub(crate) struct Tour {
    pub(crate) image: i64,
    pub(crate) state: i32,
    pub(crate) keys: u16,
    pub(crate) player: Vec<i64>,
    pub(crate) camera: (i32, i32),
    pub(crate) rand: u32,
    pub(crate) anims: Vec<Vec<i64>>,
    /// Le menu (ligne `M` : drapeau, choix, angle, reste, rayon, échelle, `+0x129BC`,
    /// `+0x129C4`) et la manette (ligne `G` : les 16 demi-mots de `g_pad`).
    pub(crate) menu: Vec<i64>,
    pub(crate) pad: Vec<u16>,
    /// Le fondu des icônes (ligne `N` : en cours, niveau, sens ; EXP-065 d2).
    pub(crate) icon: Vec<i64>,
    /// Les questions du menu (ligne `Q`, EXP-067 Save : étape, fenêtre fermée, mode, demande
    /// et premier octet du nom de la plaque ; vide dans les films plus anciens).
    pub(crate) dialog: Vec<i64>,
    /// Les images depuis le départ du tour d'avant (2 pour le premier).
    pub(crate) since: u16,
    /// Les fondus (ligne `F` : `fade_a` en cours, sens, niveau ; `fade_b` de même) et
    /// `FramesSinceLastTick` au début du tour (EXP-067).
    pub(crate) fades: Vec<i64>,
    pub(crate) tick: Option<u16>,
}

pub(crate) fn tours(text: &str) -> Vec<Tour> {
    let mut out: Vec<Tour> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "T" => out.push(Tour {
                image: f[1].parse().expect("image"),
                state: f[2].parse().expect("état"),
                keys: 0,
                player: Vec::new(),
                camera: (0, 0),
                rand: 0,
                anims: Vec::new(),
                menu: Vec::new(),
                pad: Vec::new(),
                icon: Vec::new(),
                dialog: Vec::new(),
                since: 2,
                fades: Vec::new(),
                tick: None,
            }),
            "F" => {
                let t = out.last_mut().expect("tour");
                t.fades = f[1..7].iter().map(|v| v.parse().expect("fondu")).collect();
                t.tick = Some(f[8].parse().expect("images"));
            }
            "M" => {
                out.last_mut().expect("tour").menu =
                    f[1..].iter().map(|v| v.parse().expect("champ")).collect();
            }
            "N" => {
                out.last_mut().expect("tour").icon = f[1..4]
                    .iter()
                    .map(|v| v.parse().expect("fondu des icônes"))
                    .collect();
            }
            "Q" => {
                out.last_mut().expect("tour").dialog = f[1..6]
                    .iter()
                    .map(|v| v.parse().expect("question"))
                    .collect();
            }
            "G" => {
                out.last_mut().expect("tour").pad = f[1..].iter().map(|v| hex(v) as u16).collect();
            }
            "R" => {
                assert_eq!(
                    (f[2], f[3]),
                    ("5D588B65", "00269EC3"),
                    "recette du générateur"
                );
                out.last_mut().expect("tour").rand = hex(f[1]);
            }
            "A" => out
                .last_mut()
                .expect("tour")
                .anims
                .push(f[1..].iter().map(|v| v.parse().expect("champ")).collect()),
            "K" => out.last_mut().expect("tour").keys = hex(f[1]) as u16,
            "P" => {
                out.last_mut().expect("tour").player =
                    f[1..].iter().map(|v| v.parse().expect("champ")).collect();
            }
            "C" => {
                out.last_mut().expect("tour").camera =
                    (f[1].parse().expect("x"), f[2].parse().expect("y"));
            }
            _ => {}
        }
    }
    for k in 1..out.len() {
        out[k].since = u16::try_from(out[k].image - out[k - 1].image).expect("images");
    }
    out
}

/// Le joueur dans l'ordre de la ligne `P` : x, y, vx, vy, vitesse, orientation, ordre, bits,
/// `+0x9B`, `+0x9C`.
pub(crate) fn player_line(a: &Actor) -> Vec<i64> {
    vec![
        a.x.into(),
        a.y.into(),
        a.vel_x.into(),
        a.vel_y.into(),
        a.walk_speed.into(),
        a.facing.into(),
        a.move_order.into(),
        a.move_bits.into(),
        (a.facing_plus1 as u8).into(),
        a.blocked_mark.into(),
    ]
}

/// L'animation des chibis dans l'ordre des lignes `A`.
pub(crate) fn anim_lines(field: &Field) -> Vec<Vec<i64>> {
    field
        .chibis
        .iter()
        .enumerate()
        .filter_map(|(n, c)| c.as_ref().map(|c| (n, c)))
        .map(|(n, c)| {
            let seq = c.sequence as i64;
            vec![
                n as i64,
                seq,
                seq,
                c.page as i64,
                c.time.into(),
                c.speed.into(),
                i64::from(c.active),
            ]
        })
        .collect()
}

/// Les chibis au premier tour du carnet : leurs séquences lues dans la ROM (le nom relevé par
/// `map_dump.lua`, sinon celui du personnage qui partage ses ressources), leur animation.
pub(crate) fn chibis(rom: &Rom, d: &[u8], names: &str, first: &Tour) -> Vec<Option<Chibi>> {
    let mut by_name: HashMap<String, Arc<[Track]>> = HashMap::new();
    let mut out = vec![None; 60];
    for line in names.lines().filter(|l| l.starts_with("S;")) {
        let f: Vec<&str> = line.split(';').collect();
        let n: usize = f[1].parse().expect("n°");
        let own = f[2].trim();
        let file = if own.is_empty() {
            // Le nom du personnage (`+4`), en minuscules : celui du chibi qu'il partage.
            let a = 0x4C88 + n * 0x1F0;
            String::from_utf8_lossy(&d[a + 4..a + 20])
                .trim_end_matches('\0')
                .to_lowercase()
        } else {
            own.to_owned()
        };
        let tracks = by_name
            .entry(file.clone())
            .or_insert_with(|| {
                load_chibi_tracks(rom, &file)
                    .expect("séquences du chibi")
                    .into()
            })
            .clone();
        let a = first
            .anims
            .iter()
            .find(|a| a[0] == n as i64)
            .expect("animation de départ");
        assert_eq!(
            a[1], a[2],
            "chibi {n} : séquence du lecteur = séquence retenue"
        );
        out[n] = Some(Chibi {
            tracks,
            fixed_speed: hadron_sim::adventure::FIXED_SPEED_FILES.contains(&own),
            fixed_file: hadron_sim::adventure::FIXED_SPEED_FILES.contains(&file.as_str()),
            sequence: usize::try_from(a[2]).expect("séquence"),
            page: usize::try_from(a[3]).expect("page"),
            time: i32::try_from(a[4]).expect("temps"),
            speed: i32::try_from(a[5]).expect("vitesse"),
            active: a[6] != 0,
            once: false,
        });
    }
    out
}

/// Le menu d'une ligne `M`.
pub(crate) fn menu_of(t: &Tour) -> Menu {
    let m = &t.menu;
    Menu {
        flag: m[0] as u8,
        choice: m[1] as i8,
        angle: m[2] as i32,
        remaining: m[3] as i32,
        radius: m[4] as i32,
        scale: m[5] as i32,
        after_close: m[6] as i32,
        open_mark: m[7] as i32,
        picked: None,
        enabled: [false; 7],
        label: None,
        icon_fade: IconFade {
            active: t.icon[0] != 0,
            level: t.icon[1] as i32,
            brighten: t.icon[2] != 0,
        },
    }
}

/// La manette d'une ligne `G` (`g_pad` : `+2` appuyées, `+4` relâchées, `+6` tenues, `+8` les
/// compteurs).
pub(crate) fn pad_of(t: &Tour) -> Pad {
    let g = &t.pad;
    Pad {
        pen: None,
        pressed: g[1],
        released: g[2],
        held: g[3],
        counters: std::array::from_fn(|k| g[4 + k]),
    }
}

/// La sauvegarde d'un relevé parti d'une photo (`shop_releve.lua` : `save_system.bin`,
/// `save_game.bin`, et le bloc E600 **en mémoire** `e600.bin`) ; `None` s'il en manque un.
pub fn dumped_film_save(dir: &str) -> Option<hadron_formats::Save> {
    let read = |name: &str| std::fs::read(crate::files::repo_root().join(dir).join(name)).ok();
    Some(hadron_formats::Save {
        system: Some(hadron_formats::SystemBlock::from_bytes(&read("save_system.bin")?).ok()?),
        game: Some(hadron_formats::GameBlock::from_bytes(&read("game.bin")?).ok()?),
        records: Some(read("e600.bin")?),
        broken: false,
    })
}

/// La carte d'un relevé parti d'une photo prise en pleine carte (12.4, EXP-073 : les films des
/// boutiques) : la carte de la photo (`mapctx.bin`) montée par le script du jour de la partie
/// en mémoire (`game.bin`), comme une carte entrée sans passage, puis ce qui bouge repris de la photo (`director.bin`,
/// `map_dump.log`) et du premier tour du carnet (`map_film.log`) : personnages, chibis, joueur
/// et personnage suivi, caméra, état du directeur, menu, manette, générateur. Rend aussi le
/// carnet ; `None` (annoncé) s'il manque un relevé.
// décision (outil des juges) : le script en cours n'est pas repris, ni les fondus en cours, ni la
// fenêtre du message : les photos relevées tombent entre deux scènes.
pub fn resume_map(
    rom: &Rom,
    dir: &str,
    player: &str,
) -> Option<(hadron_assets::MapStart, Vec<Tour>)> {
    let root = crate::files::repo_root().join(dir);
    let (Some(film), Some(names), Ok(d), Ok(block)) = (
        crate::files::trace(format!("{dir}/map_film.log")),
        crate::files::trace(format!("{dir}/map_dump.log")),
        std::fs::read(root.join("director.bin")),
        std::fs::read(root.join("game.bin")),
    ) else {
        eprintln!("{dir} : relevé incomplet, test ignoré.");
        return None;
    };
    let tours = tours(&film);
    // La carte de la photo (`mapctx.bin` : contexte de carte, `+0` son numéro), entrée sans
    // passage.
    let id = std::fs::read(root.join("mapctx.bin"))
        .ok()
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]) as usize)?;
    let table = hadron_assets::map_table(rom).expect("table des cartes");
    let rand = hadron_sim::Rand::from_seed(tours[0].rand);
    let field = hadron_assets::enter_map(rom, &table, id, &block, player, None, rand)
        .expect("carte de la photo");
    let sprites = hadron_assets::map_chibis(rom, &field).expect("chibis");
    let mut start = hadron_assets::MapStart::new(rom, field, sprites, table[id].picture())
        .expect("carte de départ");
    let first = &tours[0];
    let f = &mut start.field;
    f.actors = actors(&d);
    f.chibis = chibis(rom, &d, &names, first);
    f.player = usize::from(d[0x2D0]);
    f.followed = usize::try_from(word(&d, 0x4A10)).expect("suivi");
    f.camera.x = word(&d, 0x49E4);
    f.camera.y = word(&d, 0x49E8);
    // Le compteur de la mer (`D + 0x2F8`) : l'écran de mer que montre la carte.
    f.sea_clock = word(&d, 0x2F8);
    f.state = first.state;
    f.menu = Menu {
        enabled: f.menu.enabled,
        ..menu_of(first)
    };
    f.pad = pad_of(first);
    f.rand = hadron_sim::Rand::from_seed(first.rand);
    // La carte allumée depuis longtemps : ni entrée en fondu, ni arrivée en cours ; les
    // variables lues dans la partie en mémoire (`GameVarGet` : bloc `+0x2F24`, que le directeur
    // écrit directement), pas celles du tirage de l'entrée.
    f.fades = [
        hadron_sim::fade::ScreenFade::lit(0),
        hadron_sim::fade::ScreenFade::lit(1),
    ];
    f.just_entered = false;
    // Le rectangle de fenêtre (`WinRectAnim`, `D + 0x990` : `+4` en cours, `+8` les bords,
    // `+0x28` l'arrivée, `+0x38` le pas), celui de l'entrée déjà écrit.
    let edges = |at: usize| std::array::from_fn(|k| word(&d, 0x990 + at + 4 * k));
    f.scene.win_rect.active = word(&d, 0x994) != 0;
    f.scene.win_rect.rect = edges(8);
    f.scene.win_rect.to = edges(0x28);
    f.scene.win_rect.step = edges(0x38);
    f.scene.win_rect.written = true;
    f.scene.vars = hadron_assets::game_vars(&block);
    // Les zones d'`AreaTrigger` déjà franchies (`D + 0x1B0`, 4 places : le décalage du
    // déclencheur dans la table, −1 vide) : une arrivée dans une zone ne la relance pas.
    f.scene.areas = std::array::from_fn(|k| {
        usize::try_from(word(&d, 0x1B0 + 4 * k))
            .ok()
            .map(|at| at / 0x20)
    });
    // La scène d'entrée (`JumpOnce`) déjà jouée ; la dernière commande ordinaire passée
    // (`D + 0x30`, qui règle le délai d'une réplique) reprise de la photo quand elle est nulle.
    // décision (outil des juges) : une photo dont `D + 0x30` n'est pas nul garde la nôtre (il
    // faudrait la base du code, `D + 0x34` et l'en-tête du fichier) ; les photos relevées tombent
    // entre deux scènes.
    // La musique retenue par le script (`D + 0x2FD`, `D + 0x300`) et les noms des variables
    // 0x36 et 0x37 (`D + 0x1120`, `D + 0x1127`, 7 octets).
    f.scene.music_flag = d[0x2FD];
    f.scene.music_seq = word(&d, 0x300);
    if let Some(p) = f.scene.program.as_mut() {
        for (name, at) in p.names.iter_mut().zip([0x1120, 0x1127]) {
            let bytes = &d[at..at + 7];
            *name = bytes[..bytes.iter().position(|&b| b == 0).unwrap_or(7)].to_vec();
        }
        p.entered = true;
        if word(&d, 0x30) == 0 {
            p.vm.last = None;
        }
    }
    Some((start, tours))
}

/// Le banc d'essai de `PalFade` (`teleport.lua`, `HADRON_PALFADE`, EXP-073) : le script de la
/// carte réécrit comme le relevé l'a réécrit dans le jeu : chaque `PalFade` vers la teinte
/// pleine (`+4` = 0x1F) prend le mode `mode`, les autres le mode 6 (garder le mélange).
#[allow(dead_code)]
pub fn tint_pal_fades(field: &mut Field, mode: u8) {
    let Some(program) = field.scene.program.as_mut() else {
        return;
    };
    let mut code = program.vm.code_arc().to_vec();
    let mut at = 0;
    while at + 4 < code.len() && code[at + 1] != 0 {
        if code[at] == 0x3C {
            code[at + 3] = if code[at + 4] == 0x1F { mode } else { 6 };
        }
        at += usize::from(code[at + 1]);
    }
    // Le même lecteur (place, pile, tirage) sur le code réécrit.
    let old = program.vm.clone();
    program.vm = hadron_sim::adventure::vm::Vm::new(code.into(), 0);
    program.vm.pc = old.pc;
    program.vm.calls = old.calls;
    program.vm.last = old.last;
    program.vm.draw = old.draw;
    program.vm.seen = old.seen;
}
