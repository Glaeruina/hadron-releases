//! La marche sur la carte rejouée contre le jeu (EXP-065, partie c2) : depuis l'état de départ
//! relevé (`tools/bizhawk-lua/map_dump.lua` : le directeur entier), chaque tour du film
//! (`tools/bizhawk-lua/map_film.lua`, `map_walk.keys`) est rejoué par `hadron_sim::adventure`
//! avec la croix que le jeu a lue, puis le joueur et la caméra sont comparés à ce que le jeu
//! montre au tour suivant.
//!
//! Image : le jeu a tenu un carnet, tour par tour (« croix lue, puis voici où est le
//! personnage ») ; on refait chaque tour et on vérifie chaque ligne.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_assets::load_map_grid;

use hadron_assets::load_dialog_anims;
use hadron_sim::Rand;
use hadron_sim::adventure::{Camera, Dialog, Field, Menu, SceneState};
use hadron_sim::fade::ScreenFade;

pub(crate) use crate::common::director::{
    Tour, actors, anim_lines, chibis, menu_of, pad_of, player_line, tours, word,
};
use crate::files::{repo_root, rom, trace};

pub(crate) const DIR: &str = "traces/map/film";

/// L'état de départ relevé, la grille de la ROM et le carnet ; `None` (annoncé) s'il manque
/// la ROM ou un relevé.
pub(crate) fn setup() -> Option<(Field, Vec<Tour>)> {
    setup_with(&format!("{DIR}/map_film.log"))
}

/// Le même départ (`explo-map.State`), avec le carnet `film` d'un autre film.
pub(crate) fn setup_with(film: &str) -> Option<(Field, Vec<Tour>)> {
    let rom = rom()?;
    let film = trace(film)?;
    let names = trace(format!("{DIR}/map_dump.log"))?;
    let Ok(d) = std::fs::read(repo_root().join(DIR).join("director.bin")) else {
        eprintln!("{DIR}/director.bin absent : test ignoré.");
        return None;
    };
    let grid = load_map_grid(rom, "all_map000").expect("grille de all_map000");
    let bounds = [
        word(&d, 0x49F4),
        word(&d, 0x49F8),
        word(&d, 0x49FC),
        word(&d, 0x4A00),
    ];
    assert_eq!(
        grid.camera_bounds(),
        bounds,
        "bornes de la caméra lues dans attr"
    );
    let tours = tours(&film);
    assert!(tours.len() > 100, "film trop court");
    let field = Field {
        chibis: chibis(rom, &d, &names, &tours[0]),
        rand: Rand::from_seed(tours[0].rand),
        shown: Vec::new(),
        state: tours[0].state,
        menu: menu_of(&tours[0]),
        pad: pad_of(&tours[0]),
        wheel: None,
        toggled: false,
        fades: [ScreenFade::lit(0), ScreenFade::lit(1)],
        leaving: None,
        stored_actors: None,
        dialog: Dialog {
            anims: load_dialog_anims(rom)
                .expect("animations de la fenêtre")
                .into(),
            ..Dialog::default()
        },
        sounds: Vec::new(),
        footsteps: 0,
        // La musique retenue de la photo (`D + 0x2FD`, `D + 0x300`), que *Save* range.
        scene: SceneState {
            music_flag: d[0x2FD],
            music_seq: word(&d, 0x300),
            ..SceneState::default()
        },
        grid,
        actors: actors(&d),
        player: usize::from(d[0x2D0]),
        stored_player: usize::from(d[0x2D0]),
        portrait_shown: None,
        followed: usize::try_from(word(&d, 0x4A10)).expect("suivi"),
        camera: Camera {
            bounds,
            x: word(&d, 0x49E4),
            y: word(&d, 0x49E8),
        },
        crossed: None,
        warps: Vec::new(),
        warps_enabled: true,
        next_map: None,
        named_map: None,
        just_entered: false,
        cells: Vec::new(),
        doors: Vec::new(),
        sea_clock: 0,
        map: 0,
        entry_music: false,
        saved_white: false,
    };
    assert_eq!(
        player_line(&field.actors[field.player]),
        tours[0].player,
        "départ"
    );
    Some((field, tours))
}

/// Un tour de la carte rejoué : les touches que le jeu lit à la fin de ce tour (celles du tour
/// suivant), et les images qu'il compte pour la répétition : `FramesSinceLastTick` relevé au
/// début du tour suivant (ligne `F`), qui suit les retards de la console (un tour lourd de 3
/// images, le suivant d'une seule : `PartDirt` mode 1, EXP-073) ; sans lui, la durée du tour
/// d'avant, entre deux débuts de dessin (`FrameTickUpdate`) ; 2 avant le premier.
///
/// Un trou de 20 images ou plus entre deux tours (un chargement de l'annonce d'une pièce, état
/// 0x24) : la manette y a été relue (`ReadPad`) ; une seconde lecture des mêmes touches, sans
/// image comptée, efface donc appuis et relâchements comme le jeu. Les trous de 11 images (la
/// fiche de la pièce qui s'ouvre) ne la relisent pas `[CRA][hypothèse vérifiée EXP-073 : les
/// cinq trous des trois scènes téléportées ; la fonction qui relit : [INCONNU]]`. Défaut de la
/// console, non imité par le client. (Les scènes téléportées, qui ont les touches du film, lisent
/// au milieu du trou les touches réelles : `teleport_scenes::announce_read`.)
pub(crate) fn step(field: &mut Field, now: &Tour, next: &Tour) {
    field.tour(next.keys, next.tick.unwrap_or(now.since));
    if next.image - now.image >= 20 {
        field.pad.read(next.keys, 0);
    }
}

/// Rejoue le carnet : le nombre de tours identiques, ou le premier écart.
pub(crate) fn replay(mut field: Field, tours: &[Tour]) -> Result<usize, String> {
    for (n, pair) in tours.windows(2).enumerate() {
        let (now, next) = (&pair[0], &pair[1]);
        step(&mut field, now, next);
        // L'étiquette n'est pas dans la ligne `M` (jugée par les captures du client).
        let menu = Menu {
            label: None,
            ..field.menu.clone()
        };
        if field.state != next.state || menu != menu_of(next) || field.pad != pad_of(next) {
            return Err(format!(
                "après le tour {n} (image {}) : état nous {} jeu {} ; menu nous {:?} jeu {:?} ; \
                 manette nous {:?} jeu {:?}",
                now.image,
                field.state,
                next.state,
                field.menu,
                menu_of(next),
                field.pad,
                pad_of(next)
            ));
        }
        let ours = player_line(&field.actors[field.player]);
        let camera = (field.camera.x, field.camera.y);
        if ours != next.player || camera != next.camera {
            return Err(format!(
                "après le tour {n} (image {}, touches {:04X}, état {}) : joueur nous {ours:?}, jeu {:?} ; caméra nous {camera:?}, jeu {:?}",
                now.image, now.keys, now.state, next.player, next.camera
            ));
        }
        if field.rand.state() != next.rand {
            return Err(format!(
                "après le tour {n} (image {}) : générateur nous {:08X}, jeu {:08X}",
                now.image,
                field.rand.state(),
                next.rand
            ));
        }
        let anims = anim_lines(&field);
        if let Some((o, g)) = anims.iter().zip(&next.anims).find(|(o, g)| o != g) {
            return Err(format!(
                "après le tour {n} (image {}) : chibi nous {o:?}, jeu {g:?}",
                now.image
            ));
        }
    }
    Ok(tours.len() - 1)
}

#[test]
fn the_walk_matches_the_game_tour_by_tour() {
    let Some((field, tours)) = setup() else {
        return;
    };
    match replay(field, &tours) {
        Ok(n) => eprintln!(
            "{n} tours identiques au jeu (joueur, caméra, générateur, chibis, menu, manette)"
        ),
        Err(e) => panic!("{e}"),
    }
}

/// Le film n'est un juge que s'il en a besoin : sans les murs de la carte, ou sans les autres
/// personnages (le vieil homme), le rejeu doit s'écarter du jeu.
#[test]
fn the_film_needs_walls_and_characters() {
    let Some((field, tours)) = setup() else {
        return;
    };
    let mut no_walls = field.clone();
    no_walls.grid = hadron_sim::adventure::Grid::new(vec![0; 4096]);
    let walls = replay(no_walls, &tours).expect_err("sans murs, le film devrait s'écarter");
    eprintln!("sans murs : {walls}");
    let mut alone = field;
    let player = alone.player;
    for (k, a) in alone.actors.iter_mut().enumerate() {
        a.present &= k == player;
    }
    let others = replay(alone, &tours).expect_err("seul, le film devrait s'écarter");
    eprintln!("sans les autres : {others}");
}

/// Notre table de départ de la ville du parc (`hadron_assets::load_explo_map`, le client) redonne
/// l'état relevé : personnages, animations, générateur, caméra ; et le film rejoué depuis elle
/// reste identique au jeu.
#[test]
fn the_park_town_table_is_the_relevé() {
    let Some((field, tours)) = setup() else {
        return;
    };
    let town = hadron_assets::load_explo_map(rom().expect("ROM")).expect("ville du parc");
    // La table figée ne porte pas les noms (EXP-072 : elle disparaît en 12.3 c1).
    let mut relevé = field.actors.clone();
    relevé.iter_mut().for_each(|a| a.name.clear());
    assert_eq!(town.field.actors, relevé, "personnages");
    assert_eq!(town.field.chibis, field.chibis, "animations des chibis");
    assert_eq!(town.field.rand, field.rand, "générateur");
    assert_eq!(town.field.camera, field.camera, "caméra");
    assert_eq!(
        (town.field.player, town.field.followed),
        (field.player, field.followed)
    );
    match replay(town.field, &tours) {
        Ok(n) => eprintln!("depuis la table : {n} tours identiques au jeu"),
        Err(e) => panic!("depuis la table : {e}"),
    }
}

/// L'écart voulu de `player_house` (EXP-073) : sous les chaises du bas, la rangée y 192 est
/// libre, celles du dessus restent des murs.
#[test]
fn player_house_chair_wall_fixed() {
    let Some(rom) = rom() else { return };
    let grid = load_map_grid(rom, "player_house").expect("grille de player_house");
    for x in (176..216).step_by(8) {
        assert!(matches!(grid.tile_at(x, 176), 1 | 2), "mur en ({x}, 176)");
        assert!(matches!(grid.tile_at(x, 184), 1 | 2), "mur en ({x}, 184)");
        assert_eq!(grid.tile_at(x, 192), 0, "case libérée en ({x}, 192)");
    }
}
