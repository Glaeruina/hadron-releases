//! La place du Robo et la base visée par la caméra (EXP-067, Garage, G6 partie e) : calculées par
//! la simulation depuis les repères de la maquette (`nul_pos1` à 3) que le client relève à
//! chaque dessin (`DioView::nul_positions`), contre celles du jeu (le carnet : `HiRobo +
//! 0x272C`, la translation de la matrice de dessin de l'os 0), tour par tour, sur les trois
//! premiers films et ceux de la contrainte des membres (sans les lire dans le carnet, comme le client).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::garage_dio_view::DioView;
use hadron_sim::adventure::Pad;
use hadron_sim::garage::{Garage, Touch};

use crate::files::{repo_root, rom};
use crate::garage_dio_oam::{film_grab, read_dio_log, words3};

const FILMS: [&str; 5] = [
    "diorama",
    "diorama_list",
    "diorama_pose",
    "limits_a",
    "limits_b",
];

/// Rejoue la saisie du film (la logique reste celle du jeu) et note celle du client.
struct Compare<'a, 'b>(
    &'a mut hadron_client::garage_dio_view::DioPicker<'b>,
    Option<(usize, [i32; 3])>,
    &'a mut Option<(usize, [i32; 3])>,
);

impl hadron_sim::garage::polish::Picker for Compare<'_, '_> {
    fn pick(&mut self, _: &hadron_sim::garage::polish::Polish, _: i32, _: i32) -> Option<u16> {
        None
    }

    fn pick_pose(
        &mut self,
        robo: &hadron_sim::garage::pose_robo::PoseRobo,
        cam: &hadron_sim::garage::pose_edit::GestureCam,
        x: i32,
        y: i32,
    ) -> Option<(usize, [i32; 3])> {
        *self.2 = self.0.pick_pose(robo, cam, x, y);
        self.1
    }
}

#[test]
fn the_robo_is_placed_on_the_diorama_like_the_game() {
    let Some(rom) = rom() else { return };
    let Some(input) = crate::garage_dio_input::pose_input(rom) else {
        return;
    };
    let save = hadron_formats::read_save(
        &std::fs::read(repo_root().join("traces/save/sram.bin")).expect("sauvegarde"),
    )
    .expect("sauvegarde");
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let (mut tours_seen, mut bad_place, mut bad_base) = (0, 0, 0);
    let (mut grabs, mut bad_grabs, mut same_bone) = (0, 0, 0);
    for film in FILMS {
        let film_name = film;
        let dir = repo_root().join("traces/menus/garage").join(film);
        let Ok(text) = std::fs::read_to_string(dir.join("garage.log")) else {
            eprintln!("{film} absent : test ignoré.");
            return;
        };
        let (_, flags, sessions) = read_dio_log(&text);
        let (mut parts, _) =
            crate::garage_cus_oam::film_parts(rom, &flags[..6.min(flags.len())], false);
        crate::garage_dio_input::film_dioramas(rom, &mut parts, film);
        let entry = parts.dioramas.lines[parts.diorama].file.clone();
        let mut view =
            DioView::new(rom, &saved.loadout, &saved.dirt, &entry, input.decor.dirs).expect("Robo");
        for tours in &sessions {
            let mut garage = Garage::from_map(-16, [0; 5]).with_parts(parts.clone(), tours[0].rand);
            garage.enter(input.clone());
            let mut pad = Pad::default();
            let (mut game_place, mut game_base) = (None, None);
            for k in 0..tours.len() {
                let t = &tours[k];
                let before = if k == 0 {
                    t.frames
                } else {
                    tours[k - 1].frames
                };
                pad.read(t.held, before as u16);
                let p = &t.touch;
                let touch = Touch {
                    was_down: p[2] == 1,
                    down: p[6] == 1,
                    x: p[4] as i32,
                    y: p[5] as i32,
                };
                // Le rayon du client à côté du jeu : la saisie du film rejouée, la nôtre comparée.
                let film = tours.get(k + 1).and_then(film_grab);
                let mut ours = None;
                {
                    let mut client = view.picker(rom, &garage);
                    let mut picker = Compare(&mut client, film, &mut ours);
                    garage.tour_picking(&mut pad, touch, (0, 0), t.frames, &mut picker);
                }
                if let Some(g) = film {
                    grabs += 1;
                    same_bone += usize::from(ours.is_some_and(|o| o.0 == g.0));
                    if ours != Some(g) {
                        bad_grabs += 1;
                        eprintln!(
                            "{film_name} {} : saisie jeu {g:?}, nous {ours:?} (stylet {:?})",
                            t.image,
                            (touch.x, touch.y)
                        );
                    }
                }
                view.tour(&garage);
                garage.nul_pos = Some(view.nul_positions(rom, &garage).expect("repères"));
                // Le jeu à la fin de ce tour : la dernière valeur notée, jusqu'au tour suivant.
                for u in [Some(t), tours.get(k + 1)].into_iter().flatten() {
                    for (z, b) in &u.watch {
                        match z.as_str() {
                            "robo" => game_place = Some(words3(b, 0)),
                            "j0" => game_base = Some(words3(b, 0xDC)),
                            _ => {}
                        }
                    }
                }
                // Jugé pendant les écrans de *Diorama* (la base n'y sert qu'à la caméra).
                if garage.dio.is_none() {
                    continue;
                }
                tours_seen += 1;
                if game_place.is_some_and(|g| g != garage.robo_place) {
                    bad_place += 1;
                    if bad_place <= 5 {
                        eprintln!(
                            "{film_name} {} : place jeu {:?}, nous {:?}",
                            t.image, game_place, garage.robo_place
                        );
                    }
                }
                if game_base.is_some_and(|g| g != garage.robo_base) {
                    bad_base += 1;
                    if bad_base <= 5 {
                        eprintln!(
                            "{film_name} {} : base jeu {:?}, nous {:?}",
                            t.image, game_base, garage.robo_base
                        );
                    }
                }
            }
        }
    }
    eprintln!(
        "{tours_seen} tours de Diorama : place différente à {bad_place}, base différente à {bad_base} ; \
         {grabs} saisies, {bad_grabs} différentes ({same_bone} au même os)"
    );
    assert!(tours_seen > 1000, "assez de tours");
    assert_eq!(
        (bad_place, bad_base),
        (0, 0),
        "place ou base du Robo différente du jeu"
    );
    assert!(grabs >= 12, "les saisies des films");
    assert_eq!(bad_grabs, 0, "saisie différente de celle du jeu");
}
