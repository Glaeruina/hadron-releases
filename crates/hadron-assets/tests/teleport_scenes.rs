//! Les scènes relevées par téléportation (12.4 par commande, EXP-073) : depuis la photo de départ
//! de `teleport.sh` (`teleport_releve.lua` : `director.bin`, la partie en mémoire), chaque tour
//! de la carte rejoué avec les touches du relevé, comparé au carnet du jeu.
//!
//! Image : on reprend la partie là où la photo l'a figée (le jour et la carte déjà changés par
//! la téléportation), on rejoue les touches, et la carte doit suivre le carnet tour par tour.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use crate::common::director::{dumped_film_save, resume_map, tint_pal_fades};
use crate::common::items_view::{keys_at, read_keys};
use crate::files::{rom, trace};
use crate::map_walk::{replay, step};
use crate::npc_scene::{come_back, compare};

/// Le changement de carte au tour `n` (comme `day1_map.rs`) : les pas 0 à 5 ne font que lire
/// la manette ; le pas 6 monte la carte (`pass_to_map`, son script, sa scène d'arrivée), puis
/// attend l'horloge : une lecture de la manette de plus, avec les touches de l'image d'avant
/// la fin du tour (un retard de la console). Rend le tour où la carte est montée. `tint` : le
/// banc d'essai de `PalFade`, le script de la carte montée réécrit comme dans le relevé.
fn pass(
    dir: &str,
    tint: Option<u8>,
    field: &mut hadron_sim::adventure::Field,
    tours: &[crate::map_walk::Tour],
    n: usize,
) -> Result<usize, String> {
    for j in n..(n + 6).min(tours.len() - 1) {
        let frames = tours[j].tick.unwrap_or(tours[j].since);
        field.pad.read(tours[j + 1].keys, frames);
    }
    let n = n + 6;
    if n + 1 >= tours.len() {
        return Ok(n);
    }
    let rom = rom().expect("ROM");
    let root = crate::files::repo_root().join(dir);
    let read = |name: &str| std::fs::read(root.join(name)).map_err(|e| format!("{name} : {e}"));
    let block = read("game.bin")?;
    let save = dumped_film_save(dir).ok_or("sauvegarde absente")?;
    let saved = hadron_assets::read_saved_game(rom, &save).map_err(|e| e.to_string())?;
    let table = hadron_assets::map_table(rom).map_err(|e| e.to_string())?;
    hadron_assets::pass_to_map(rom, &table, &block, &saved.player.0, field)
        .map_err(|e| format!("passage (tour {n}) : {e}"))?;
    if let Some(mode) = tint {
        tint_pal_fades(field, mode);
    }
    // Les touches du pilote, image par image (mêmes n° d'images que le carnet).
    let keys = read_keys(&String::from_utf8_lossy(&read("../play/play.keys")?));
    field.pad.read(keys_at(&keys, tours[n + 1].image - 1).0, 1);
    Ok(n)
}

/// Le carnet rejoué en traversant les films, les combats et les changements de carte : un trou
/// de plus de 100 images doit arrêter la carte à ce tour, puis la carte est reprise
/// (`come_back`) ; rend la carte à la fin, ou le premier écart.
fn replay_with_returns(
    dir: &str,
    tint: Option<u8>,
    field: hadron_sim::adventure::Field,
    tours: &[crate::map_walk::Tour],
) -> Result<(usize, hadron_sim::adventure::Field), String> {
    replay_across(dir, tint, field, tours, &[])
}

/// Comme [`replay_with_returns`] ; `returned` : ce que le jeu pose au retour. Une mission : son
/// résultat (1 gagnée, 2 perdue puis *No*, 0 sortie par *Quit*), dans la variable de son
/// `SubjectBattle`, avec l'état du sujet (3 gagnée, 2 sinon : l'octet de la partie 3 ou 1). Le
/// concours de nettoyage : le rang et le gain, dans les deux variables de son `BrushBattle`.
fn replay_across(
    dir: &str,
    tint: Option<u8>,
    mut field: hadron_sim::adventure::Field,
    tours: &[crate::map_walk::Tour],
    returned: &[i32],
) -> Result<(usize, hadron_sim::adventure::Field), String> {
    // (Le banc d'essai des teintes réécrit le mode de `PalFade` dans notre script : ses
    // commandes ne sont pas comparées.)
    let mut commands = if tint.is_some() {
        Default::default()
    } else {
        commands_of(dir)
    };
    let film_keys = std::fs::read(
        crate::files::repo_root()
            .join(dir)
            .join("../play/play.keys"),
    )
    .map(|b| read_keys(&String::from_utf8_lossy(&b)))
    .unwrap_or_default();
    let mut n = 0;
    while n + 1 < tours.len() {
        if field.loading().is_some()
            || field.loading_named().is_some()
            || field.loading_day().is_some()
        {
            n = pass(dir, tint, &mut field, tours, n)?;
            continue;
        }
        let (now, next) = (&tours[n], &tours[n + 1]);
        if next.image - now.image > 100 {
            let stopped = field.tour(next.keys, next.tick.unwrap_or(now.since));
            if !stopped {
                return Err(format!(
                    "tour {n} (image {}) : la carte ne s'arrête pas",
                    now.image
                ));
            }
            same_commands(&mut commands, &field, now.image, now.image + 2)
                .map_err(|e| format!("{e} (tour {n})"))?;
            // L'arcade (`GameFlowLoop`, état `0xC`) : son résultat posé dans la variable de la
            // demande ; l'argent de ses trophées ajouté à la partie.
            if field.leaving == Some(hadron_sim::adventure::ARCADE) {
                let var = field.scene.arcade.ok_or("arcade sans variable")?;
                let (result, money) = match returned {
                    [result] => (*result, 0),
                    [result, money] => (*result, *money),
                    _ => return Err("arcade sans résultat attendu".to_owned()),
                };
                let white = next.fades.get(5).is_some_and(|&l| l > 0);
                let pad = crate::map_walk::pad_of(next);
                field = crate::common::map_return::come_back_writing_all(
                    &field,
                    (next.rand, next.keys, white, pad),
                    &[(var as usize, result)],
                )
                .ok_or_else(|| format!("retour (tour {n}) : générateur introuvable"))?;
                field.scene.money += money;
                compare(&field, now, next).map_err(|e| format!("{e} (tour {n})"))?;
                n += 1;
                continue;
            }
            // La survie (`GameFlowLoop`, état `0x30`) : le résultat, la récompense et les
            // victoires posés dans les trois variables de la demande ; l'argent des combats
            // gagnés et la récompense ajoutés à la partie.
            if field.leaving == Some(hadron_sim::adventure::SURVIVE) {
                let req = field.scene.survive.ok_or("survie sans demande")?;
                let [result, reward, wins, gained] = returned else {
                    return Err("survie sans résultat attendu".to_owned());
                };
                let white = next.fades.get(5).is_some_and(|&l| l > 0);
                let pad = crate::map_walk::pad_of(next);
                field = crate::common::map_return::come_back_writing_all(
                    &field,
                    (next.rand, next.keys, white, pad),
                    &[
                        (req.result_var as usize, *result),
                        (req.money_var as usize, *reward),
                        (req.wins_var as usize, *wins),
                    ],
                )
                .ok_or_else(|| format!("retour (tour {n}) : générateur introuvable"))?;
                field.scene.money += gained;
                compare(&field, now, next).map_err(|e| format!("{e} (tour {n})"))?;
                n += 1;
                continue;
            }
            // Le concours de nettoyage (`GameFlowLoop`, état `0x2E`) : le rang et le gain
            // posés dans les deux variables de la demande.
            if field.leaving == Some(hadron_sim::adventure::BRUSH) {
                let req = field.scene.brush.clone().ok_or("concours sans demande")?;
                check_brush_pick(dir, &field, &req)?;
                let [rank, gain] = returned else {
                    return Err("concours sans rang ni gain attendus".to_owned());
                };
                let white = next.fades.get(5).is_some_and(|&l| l > 0);
                let pad = crate::map_walk::pad_of(next);
                field = crate::common::map_return::come_back_writing_all(
                    &field,
                    (next.rand, next.keys, white, pad),
                    &[
                        (req.rank_var as usize, *rank),
                        (req.gain_var as usize, *gain),
                    ],
                )
                .ok_or_else(|| format!("retour (tour {n}) : générateur introuvable"))?;
                compare(&field, now, next).map_err(|e| format!("{e} (tour {n})"))?;
                n += 1;
                continue;
            }
            // Le résultat posé au retour : 1 pour un combat (gagné : l'adversaire du pilote est
            // à 1 PV), rien pour un film.
            let battle = field.scene.script.as_ref().and_then(|s| s.battle.clone());
            field = match battle
                .as_ref()
                .and_then(|b| Some((b.mission?, b.result_var)))
            {
                Some((subject, var)) => {
                    if field.leaving != Some(hadron_sim::adventure::MISSION) {
                        return Err(format!("tour {n} : la carte ne sort pas en mission"));
                    }
                    let result = *returned.first().ok_or("mission sans résultat attendu")?;
                    let white = next.fades.get(5).is_some_and(|&l| l > 0);
                    let pad = crate::map_walk::pad_of(next);
                    let mut f = crate::common::map_return::come_back_writing(
                        &field,
                        (next.rand, next.keys, white, pad),
                        Some((var as usize, result)),
                    )
                    .ok_or_else(|| format!("retour (tour {n}) : générateur introuvable"))?;
                    f.scene
                        .subjects
                        .insert(subject, if result == 1 { 3 } else { 2 });
                    f
                }
                None => come_back(&field, next, i32::from(battle.is_some()))
                    .ok_or_else(|| format!("retour (tour {n}) : générateur introuvable"))?,
            };
        } else {
            match announce_read(&film_keys, now, next) {
                Some(keys) => {
                    field.tour(keys, next.tick.unwrap_or(now.since));
                    field.pad.read(next.keys, next.tick.unwrap_or(0));
                }
                None => step(&mut field, now, next),
            }
            same_commands(&mut commands, &field, now.image, next.image)
                .map_err(|e| format!("{e} (tour {n})"))?;
        }
        // Diagnostic (`HADRON_NPC=<n° de chibi>`) : le personnage de ce sprite, tour par tour.
        if let Some(k) = std::env::var("HADRON_NPC")
            .ok()
            .and_then(|v| v.parse::<u8>().ok())
            && let Some(a) = field.actors.iter().find(|a| a.index == k && a.has_sprite)
        {
            let c = field.chibis[usize::from(k)].as_ref();
            eprintln!(
                "  image {} : chibi {:?} ; trajet pas {} attente {} imposée {} ({}) ; orientation {} mode {}",
                next.image,
                c.map(|c| (c.sequence, c.page, c.time, c.speed)),
                a.route.step,
                a.route.wait,
                a.route.forced_facing,
                a.route.forced,
                a.facing,
                a.mode
            );
        }
        compare(&field, now, next).map_err(|e| format!("{e} (tour {n})"))?;
        n += 1;
    }
    Ok((tours.len() - 1, field))
}

/// Le chargement d'une annonce de pièce (état 0x24) qui fait un trou de 12 images ou plus : le
/// jeu lit la manette au milieu du trou, 4 images avant sa fin, sur les touches réelles du film
/// (un appui bref y est vu, puis relâché à la lecture de la fin), puis à la fin (`next.keys`),
/// les compteurs de répétition avancés de `FramesSinceLastTick` (`next.tick` : A appuyé à la
/// fin du trou, le jeu compte 9 et 10, rival_guide_yes, images 479 et 526).
/// Rend les touches de la lecture du milieu, ou `None` hors de ce cas (`map_walk::step`).
/// `[CRA][hypothèse vérifiée AJ3 : les cinq trous de 17 à 24 images des pièces données par CAT,
/// rival_cat_yes (A appuyé 2 images sur 16) ; la fenêtre qui colle : fin − 4 ou fin − 3 ;
/// les trous de 20 images ou plus d'avant (relus aux mêmes touches) en sont un cas ; la
/// fonction qui lit : [INCONNU]]`. Défaut de la console, non imité par le client.
pub(crate) fn announce_read(
    keys: &std::collections::BTreeMap<i64, (u16, bool)>,
    now: &crate::map_walk::Tour,
    next: &crate::map_walk::Tour,
) -> Option<u16> {
    (now.state == 0x24 && next.image - now.image >= 12 && !keys.is_empty())
        .then(|| keys_at(keys, next.image - 4).0)
}

/// Le tirage du Robo du concours, depuis le générateur de la carte arrêtée et le dernier tiré de
/// la partie (`hadron_assets::brush_pick`), contre la ligne `Q` du carnet du concours
/// (`brush_film.lua` : le générateur et le dernier tiré à l'entrée de `BrushContestRun`, les
/// cinq pièces du Robo) ; sans carnet, rien n'est comparé.
fn check_brush_pick(
    dir: &str,
    field: &hadron_sim::adventure::Field,
    req: &hadron_sim::adventure::BrushRequest,
) -> Result<(), String> {
    let film = dir.trim_end_matches("/shots");
    let Some(log) = trace(format!("{film}-brush/shots/brush_film.log")) else {
        return Ok(());
    };
    let Some(q) = log.lines().find(|l| l.starts_with("Q;")) else {
        return Ok(());
    };
    let f: Vec<&str> = q.split(';').collect();
    let (rand, picked) = (
        u32::from_str_radix(f[2], 16).expect("générateur"),
        f[3].parse::<usize>().expect("tiré"),
    );
    let rom = rom().ok_or("ROM")?;
    let lines = hadron_assets::load_brush_list(rom, &req.list).map_err(|e| e.to_string())?;
    let block = std::fs::read(crate::files::repo_root().join(dir).join("game.bin"))
        .map_err(|e| e.to_string())?;
    let mut r = field.rand.clone();
    let k = hadron_assets::brush_pick(lines.len(), block[hadron_assets::BRUSH_LAST_PICK], &mut r);
    let (robo, _) =
        hadron_assets::load_commander_robo(rom, &lines[k].commander).map_err(|e| e.to_string())?;
    let ours = (
        k,
        r.state(),
        [robo.body, robo.gun, robo.bomb, robo.pod, robo.legs].join(";"),
    );
    let game = (picked, rand, f[4..9].join(";"));
    if ours != game {
        return Err(format!(
            "{dir} : le tirage du concours (nous, le jeu) : {ours:?}, {game:?}"
        ));
    }
    eprintln!(
        "{dir} : Robo n° {k} tiré ({}), comme le jeu",
        lines[k].commander
    );
    Ok(())
}

/// Les commandes que le jeu a jouées, par image (`story_film.lua`, lignes `SC;image;code;16
/// octets` ; dans un relevé de `teleport_fight.sh`, celles de `npc_film.log`), hors
/// déclencheurs ; vide sans carnet.
fn commands_of(dir: &str) -> std::collections::HashMap<i64, Vec<[u8; 16]>> {
    let mut out: std::collections::HashMap<i64, Vec<[u8; 16]>> = Default::default();
    for line in trace(format!("{dir}/story_film.log"))
        .or_else(|| trace(format!("{dir}/npc_film.log")))
        .unwrap_or_default()
        .lines()
    {
        let f: Vec<&str> = line.split(';').collect();
        // Hors déclencheurs (codes 0 à 4, lus au chargement de la carte), comme `day1_map`.
        if f.len() == 4
            && f[0] == "SC"
            && f[3].len() == 32
            && f[2].parse::<u8>().is_ok_and(|c| c > 4)
        {
            let mut bytes = [0u8; 16];
            for (k, b) in bytes.iter_mut().enumerate() {
                *b = u8::from_str_radix(&f[3][2 * k..2 * k + 2], 16).expect("hexa");
            }
            out.entry(f[1].parse().expect("image"))
                .or_default()
                .push(bytes);
        }
    }
    out
}

/// Les commandes jouées par notre tour, octet par octet, contre celles du jeu aux images
/// `from..to` (comme le juge du jour 1, `day1_map`, avec les octets : la réplique choisie, la
/// somme posée…). Sans carnet, rien n'est comparé.
///
/// Un tour lourd peut finir son script après le changement d'image de l'émulateur : ses
/// dernières commandes sont alors notées à l'image `to` (rival_elsa_yes, image 3 079 : le
/// message fermé, l'argent retiré, `SePlay`, puis la suite à 3 080). Si nos commandes sont celles
/// du jeu suivies exactement des premières de l'image `to`, celles-ci sont rattachées au tour et
/// retirées de l'image suivante.
fn same_commands(
    commands: &mut std::collections::HashMap<i64, Vec<[u8; 16]>>,
    field: &hadron_sim::adventure::Field,
    from: i64,
    to: i64,
) -> Result<(), String> {
    if commands.is_empty() {
        return Ok(());
    }
    let game: Vec<[u8; 16]> = (from..to)
        .filter_map(|i| commands.get(&i))
        .flatten()
        .copied()
        .collect();
    let ours = &field.scene.played_bytes;
    let spill = ours.len().saturating_sub(game.len());
    if spill > 0
        && ours.starts_with(&game)
        && commands
            .get(&to)
            .is_some_and(|next| next.starts_with(&ours[game.len()..]))
    {
        commands.entry(to).and_modify(|next| {
            next.drain(..spill);
        });
        return Ok(());
    }
    if *ours != game {
        let hex = |v: &[[u8; 16]]| {
            v.iter()
                .map(|b| b.iter().map(|x| format!("{x:02X}")).collect::<String>())
                .collect::<Vec<_>>()
        };
        return Err(format!(
            "commandes de l'image {from} : nous {:?}, jeu {:?}",
            hex(&field.scene.played_bytes),
            hex(&game)
        ));
    }
    Ok(())
}

/// La carte de la photo `dir`, prête (l'argent et la saleté de la partie, comme le client) ; ses
/// tours ; et l'argent de départ.
fn start(
    dir: &str,
) -> Option<(
    hadron_sim::adventure::Field,
    Vec<crate::map_walk::Tour>,
    i32,
)> {
    let rom = rom()?;
    let Some(save) = dumped_film_save(dir) else {
        eprintln!("{dir} : sauvegarde absente, test ignoré.");
        return None;
    };
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let (start, tours) = resume_map(rom, dir, &saved.player.0)?;
    let block = std::fs::read(crate::files::repo_root().join(dir).join("game.bin")).ok()?;
    let money = i32::from_le_bytes([block[0x18], block[0x19], block[0x1A], block[0x1B]]);
    let mut field = start.field;
    field.scene.money = money;
    field.scene.dirt = hadron_assets::owned_dirt(&block);
    Some((field, tours, money))
}

/// Le nettoyeur ANDRO de la ville du parc (jour 21) : la question, `PartDirt` mode 3 (le prix
/// dans la variable 0x2A), la question Oui / Non, `SystemFlagSet` 0x3E, `PartDirt` mode 1 (tout
/// propre, l'annonce de retour au Robo), l'argent retiré par `SetVar` (destination 4).
#[test]
fn the_andro_cleaning_replays() {
    let dir = "traces/teleport/andro/releve";
    let Some((field, tours, money)) = start(dir) else {
        return;
    };
    match replay(field.clone(), &tours) {
        Ok(n) => eprintln!("{dir} : {n} tours identiques au jeu"),
        Err(e) => panic!("{dir} : {e}"),
    }
    let mut field = field;
    for pair in tours.windows(2) {
        step(&mut field, &pair[0], &pair[1]);
    }
    // Le relevé : 2 566 → 2 066 (story_film.log, lignes GM).
    assert_eq!(field.scene.vars[0x2A], 500, "le prix du nettoyage");
    assert_eq!(
        field.scene.money,
        money - 500,
        "l'argent après le nettoyage"
    );
    // Le script du jour 21 pose le niveau 1 (`+0x10`), le plus bas des niveaux de saleté.
    assert_eq!(
        field.scene.dirt_sets,
        [1],
        "le niveau posé à toutes les pièces"
    );
    assert_eq!(field.scene.dirt, 0);
    assert_eq!(
        field.scene.system.get(&0x3E),
        Some(&0),
        "le compteur + 0xB24"
    );
    // Nos écritures dans le bloc de départ redonnent le bloc du jeu en fin de relevé : la table
    // de saleté (`+0x220` à la fin des jambes), l'argent, le compteur `+0xB24`.
    let root = crate::files::repo_root().join(dir);
    let (Ok(mut block), Ok(end)) = (
        std::fs::read(root.join("game.bin")),
        std::fs::read(root.join("save_game_end.bin")),
    ) else {
        return;
    };
    let rom = rom().expect("ROM");
    let common: hadron_formats::Common =
        hadron_assets::read_sheet(rom, hadron_assets::COMMON_FILE, hadron_formats::COMMON_SIZE)
            .expect("cmn001");
    let rules = hadron_assets::dirt_rules(&common);
    for &level in &field.scene.dirt_sets {
        hadron_assets::store_dirt_level(rom, &mut block, &rules, level);
    }
    hadron_assets::store_money(&mut block, field.scene.money as u32);
    hadron_assets::store_system_values(&mut block, &field.scene.system);
    let dirt = 0x220..0xA40 + 8 * 27;
    let first = dirt.clone().find(|&k| block[k] != end[k]);
    assert_eq!(first, None, "la table de saleté (premier octet différent)");
    assert_eq!(
        block[0x18..0x1C],
        end[0x18..0x1C],
        "l'argent dans la partie"
    );
    assert_eq!(
        block[0xB24..0xB28],
        end[0xB24..0xB28],
        "le compteur + 0xB24"
    );
}

/// Le vendeur de chiffons ANDRO de `parts_shop` (jour 5) : Oui / Non, puis la question à trois
/// réponses (la liste de trois lignes, le cadre de la séquence 1 de `msg_menu`), Oui / Non,
/// l'achat du premier chiffon (300).
#[test]
fn the_cloth_seller_replays() {
    let dir = "traces/teleport/andro_cloth/releve";
    let Some((field, tours, money)) = start(dir) else {
        return;
    };
    match replay(field.clone(), &tours) {
        Ok(n) => eprintln!("{dir} : {n} tours identiques au jeu"),
        Err(e) => panic!("{dir} : {e}"),
    }
    let mut field = field;
    let mut three = false;
    for pair in tours.windows(2) {
        step(&mut field, &pair[0], &pair[1]);
        three |= field.dialog.three && field.dialog.list.count == 3;
    }
    assert!(three, "la liste de trois lignes ouverte");
    // Le relevé : 2 566 → 2 266 (story_film.log, lignes GM).
    assert_eq!(field.scene.money, money - 300, "l'argent après l'achat");
    // Nos écritures dans le bloc de départ redonnent la table des objets (drapeaux `+0xA5`,
    // nombres `+0xC3`) et l'argent du bloc du jeu en fin de relevé.
    let root = crate::files::repo_root().join(dir);
    let (Ok(mut block), Ok(end)) = (
        std::fs::read(root.join("game.bin")),
        std::fs::read(root.join("save_game_end.bin")),
    ) else {
        return;
    };
    let rom = rom().expect("ROM");
    for (genre, name, n) in &field.scene.gifts {
        hadron_assets::give_part(rom, &mut block, *genre, name, *n);
    }
    hadron_assets::store_money(&mut block, field.scene.money as u32);
    assert_ne!(
        block[0xA5..0xE1],
        std::fs::read(root.join("game.bin")).unwrap()[0xA5..0xE1]
    );
    assert_eq!(block[0xA5..0xE1], end[0xA5..0xE1], "la table des objets");
    assert_eq!(
        block[0x18..0x1C],
        end[0x18..0x1C],
        "l'argent dans la partie"
    );
}

/// L'échange de MANB d'`all_map001` (jour 5, 25 `ITM06` posés par `HADRON_POKE`) : le compte
/// (`PartGive` mode 2), le retrait de 20 `ITM06` (mode 1, sans annonce), le don d'un `ITM05`
/// (mode 0, l'annonce).
#[test]
fn the_manb_trade_replays() {
    let dir = "traces/teleport/manb_trade/releve";
    let Some((field, tours, _)) = start(dir) else {
        return;
    };
    match replay(field.clone(), &tours) {
        Ok(n) => eprintln!("{dir} : {n} tours identiques au jeu"),
        Err(e) => panic!("{dir} : {e}"),
    }
    let mut field = field;
    for pair in tours.windows(2) {
        step(&mut field, &pair[0], &pair[1]);
    }
    assert_eq!(
        field.scene.gifts,
        [(14, "ITM06".to_owned(), -20), (14, "ITM05".to_owned(), 1)],
        "le retrait puis le don"
    );
    let root = crate::files::repo_root().join(dir);
    let (Ok(mut block), Ok(end)) = (
        std::fs::read(root.join("game.bin")),
        std::fs::read(root.join("save_game_end.bin")),
    ) else {
        return;
    };
    let rom = rom().expect("ROM");
    for (genre, name, n) in &field.scene.gifts {
        hadron_assets::give_part(rom, &mut block, *genre, name, *n);
    }
    assert_eq!(block[0xA5..0xE1], end[0xA5..0xE1], "la table des objets");
}

/// M6-c0, lot a : le repas de la cafétéria (jour 21 ; trois sous-messages, la jauge de Fusion de
/// 100 à 48 par la variable 0x1C) et la revente de dioramas (`goods_shop` : les comptes d'après
/// un nom de variable ; `DIO02_4` possédé deux fois, vendu une fois). Rejoués tour par tour,
/// puis la partie : les dioramas, la jauge, l'argent de la dernière photo.
#[test]
fn the_meal_and_the_diorama_sale_replay() {
    for (name, gifts) in [
        ("meal", vec![]),
        ("sell_dio", vec![(13, "DIO02_4".to_owned(), -1)]),
    ] {
        let dir = format!("traces/teleport/{name}/releve");
        let Some((field, tours, _)) = start(&dir) else {
            continue;
        };
        match replay(field.clone(), &tours) {
            Ok(n) => eprintln!("{dir} : {n} tours identiques au jeu"),
            Err(e) => panic!("{dir} : {e}"),
        }
        let mut field = field;
        for pair in tours.windows(2) {
            step(&mut field, &pair[0], &pair[1]);
        }
        assert_eq!(field.scene.gifts, gifts, "{name} : les pièces");
        let root = crate::files::repo_root().join(&dir);
        let mut block = std::fs::read(root.join("game.bin")).expect("photo du début");
        let end = std::fs::read(root.join("save_game_end.bin")).expect("photo de la fin");
        let rom = rom().expect("ROM");
        for (genre, part, n) in &field.scene.gifts {
            hadron_assets::give_part(rom, &mut block, *genre, part, *n);
        }
        if field.scene.gauge_set {
            hadron_assets::set_fusion_gauge(&mut block, field.scene.gauge);
        }
        hadron_assets::store_money(&mut block, field.scene.money as u32);
        assert_eq!(block[0x29..0xA5], end[0x29..0xA5], "{name} : les dioramas");
        assert_eq!(block[0xB18..0xB1C], end[0xB18..0xB1C], "{name} : la jauge");
        assert_eq!(block[0x18..0x1C], end[0x18..0x1C], "{name} : l'argent");
        let v = 0x2F24 + 4 * 0x1C;
        let gauge_var = i32::from_le_bytes(end[v..v + 4].try_into().expect("4 octets"));
        assert_eq!(
            field.scene.vars[0x1C], gauge_var,
            "{name} : la variable 0x1C"
        );
    }
}

/// M6-c0, lot b : la première sauvegarde d'une partie (l'état mis à 0 par `HADRON_POKE="14=00"`) :
/// les trois écritures, chacune attendue (étapes 30, 40, 50 : 28, 4 et 176 tours).
#[test]
fn the_first_save_waits_for_its_three_blocks() {
    let dir = "traces/teleport/first_save/releve";
    let Some((field, tours, _)) = start(dir) else {
        return;
    };
    let mut field = field;
    let mut waits = std::collections::BTreeMap::new();
    for pair in tours.windows(2) {
        step(&mut field, &pair[0], &pair[1]);
        // (Posé par le client au rangement de la carte.)
        field.dialog.first_save |= field.dialog.store_requested;
        let (ours, theirs) = (field.dialog.save_step, pair[1].dialog[0]);
        assert_eq!(
            i64::from(ours),
            theirs,
            "étape de Save, image {}",
            pair[1].image
        );
        compare(&field, &pair[0], &pair[1]).unwrap_or_else(|e| panic!("{dir} : {e}"));
        *waits.entry(ours).or_insert(0) += 1;
    }
    assert_eq!([30, 40, 50].map(|s| waits[&s]), [28, 4, 176]);
    eprintln!("{dir} : {} tours identiques au jeu", tours.len() - 1);
}

/// IBUKI d'`all_map003` au jour 7 (`v7` = 300) : la longue scène de `0x04E4`, avec
/// `ActorSetSolid` en mode 6 puis 7 sur le héros, Saki, Tohru et IBUKI (tous présents), des
/// marches, jusqu'au combat qui la termine (le carnet de la carte s'arrête là).
#[test]
fn the_ibuki_scene_replays() {
    let dir = "traces/teleport/ibuki7/releve";
    let Some((field, tours, _)) = start(dir) else {
        return;
    };
    match replay(field, &tours) {
        Ok(n) => eprintln!("{dir} : {n} tours identiques au jeu"),
        Err(e) => panic!("{dir} : {e}"),
    }
}

/// Saki sur `ship_deck` au jour 15 (`v7` = 110) : les répliques, le film 3 (la carte rangée puis
/// reprise), puis `Bg3AutoScroll` : la mer défile seule d'un pixel par tour.
#[test]
fn the_ship_deck_sea_scene_replays() {
    let dir = "traces/teleport/ship_deck15/releve";
    let Some((field, tours, _)) = start(dir) else {
        return;
    };
    match replay_with_returns(dir, None, field, &tours) {
        Ok((n, field)) => {
            eprintln!("{dir} : {n} tours identiques au jeu");
            assert!(field.scene.sea_auto, "la mer défile");
            assert!(field.scene.sea_x < 0);
        }
        Err(e) => panic!("{dir} : {e}"),
    }
}

/// La chambre de l'hôtel au jour 16 (`v7` = 400), une scène d'arrivée (`JumpOnce`) : le héros
/// entre à pied depuis le couloir (le changement de carte est rejoué), puis `PalFade` : la
/// carte, la mer et les chibis au noir en 40 tours (42 avec l'arrêt), le retour en 7.
#[test]
fn the_hotel_room_fade_replays() {
    let dir = "traces/teleport/hotel16/releve";
    let Some((field, tours, _)) = start(dir) else {
        return;
    };
    match replay_with_returns(dir, None, field, &tours) {
        Ok((n, field)) => {
            eprintln!("{dir} : {n} tours identiques au jeu");
            let fades = field.scene.pal_fades;
            assert_eq!(fades.last, Some((2, 0, 0, 7)), "le dernier fondu");
            assert_eq!(fades.levels[0].level, 0, "la carte revenue à ses couleurs");
        }
        Err(e) => panic!("{dir} : {e}"),
    }
}

/// Le banc d'essai de `PalFade` : la même scène, le mode du fondu réécrit dans le jeu (blanc,
/// gris, sépia, négatif) et le retour en mode 6 (le mélange gardé) ; la logique ne change pas
/// (mêmes durées), les niveaux gardent le mélange imposé.
#[test]
fn the_tinted_hotel_fades_replay() {
    for (name, mode, blend) in [
        ("white", 1, 1),
        ("gray", 3, 3),
        ("sepia", 4, 2),
        ("negative", 5, 4),
    ] {
        let dir = format!("traces/teleport/hotel16_{name}/releve");
        let Some((field, tours, _)) = start(&dir) else {
            continue;
        };
        match replay_with_returns(&dir, Some(mode), field, &tours) {
            Ok((n, field)) => {
                eprintln!("{dir} : {n} tours identiques au jeu");
                let level = field.scene.pal_fades.levels[0];
                assert_eq!((level.level, level.blend_mode), (0, blend), "{name}");
            }
            Err(e) => panic!("{dir} : {e}"),
        }
    }
}

/// Le pont du bateau au jour 0 : le héros entre à pied depuis le couloir ; au chargement de la
/// carte, `BgScrollStop`, `BgScrollPreset` et `BgScrollRun` : le pont tangue en boucle (les
/// sprites suivent : leur place à l'écran est dans le carnet), une réplique par-dessus.
#[test]
fn the_ship_deck_sway_replays() {
    let dir = "traces/teleport/ship_deck0/releve";
    let Some((field, tours, _)) = start(dir) else {
        return;
    };
    match replay_with_returns(dir, None, field, &tours) {
        Ok((n, field)) => {
            eprintln!("{dir} : {n} tours identiques au jeu");
            let sway = &field.scene.map_scroll;
            assert!(sway.active && sway.looping, "le tangage en boucle");
            assert_eq!(field.scene.scroll_kept, Some(30));
        }
        Err(e) => panic!("{dir} : {e}"),
    }
}

/// `neo_labo_A` au jour 12 (`v7` = 270) : la zone au sol, la question d'avant combat, une
/// réplique, puis `PortraitShow` (le portrait de l'adversaire, expression 2) juste avant
/// `BattleStart` ; le combat gagné, la carte reprise et la suite de la scène.
#[test]
fn the_labo_portrait_show_replays() {
    let dir = "traces/teleport/labo12/releve";
    let Some((field, tours, _)) = start(dir) else {
        return;
    };
    match replay_with_returns(dir, None, field, &tours) {
        Ok((n, _)) => eprintln!("{dir} : {n} tours identiques au jeu"),
        Err(e) => panic!("{dir} : {e}"),
    }
}

/// La même scène du labo jouée jusqu'après le combat (12.5, M0 : l'aide « adversaire à 1 PV »
/// aux deux passages de la téléportation) : la carte s'arrête, le combat gagné, la carte reprise
/// et la suite de la scène.
#[test]
fn the_labo_scene_crosses_its_fight() {
    let dir = "traces/teleport/labo12_fight/releve";
    let Some((field, tours, _)) = start(dir) else {
        return;
    };
    assert!(
        tours.windows(2).any(|w| w[1].image - w[0].image > 100),
        "le carnet traverse un combat"
    );
    match replay_with_returns(dir, None, field, &tours) {
        Ok((n, _)) => eprintln!("{dir} : {n} tours identiques au jeu"),
        Err(e) => panic!("{dir} : {e}"),
    }
}

/// Une mission relevée (12.5, M1) : le héros entre à pied, parle au guide, répond *Yes* ; la
/// carte sort par `SubjectBattle` mode 0 ; le résultat du relevé est posé au retour, et la suite
/// de la scène (ce que dit le guide) doit suivre le carnet.
fn mission_scene(name: &str, result: i32) {
    let dir = format!("traces/teleport/{name}/releve");
    let Some((field, tours, _)) = start(&dir) else {
        return;
    };
    assert!(
        tours.windows(2).any(|w| w[1].image - w[0].image > 100),
        "{dir} : le carnet traverse la mission"
    );
    match replay_across(&dir, None, field, &tours, &[result]) {
        Ok((n, _)) => eprintln!("{dir} : {n} tours identiques au jeu (résultat {result})"),
        Err(e) => panic!("{dir} : {e}"),
    }
}

/// Les trois missions gagnées : temps limité, pistolet imposé, combo.
#[test]
fn the_won_missions_replay() {
    for name in ["mis_time", "mis_gun", "mis_combo"] {
        mission_scene(name, 1);
    }
}

/// Les missions perdues, quittées par *Quit* après *TRY AGAIN? Yes* : la variable vaut 0.
#[test]
fn the_lost_missions_left_by_quit_replay() {
    for name in ["mis_combo_failed", "mis_time_lost", "mis_time_up"] {
        mission_scene(name, 0);
    }
}

/// La mission perdue, puis *No* à *TRY AGAIN?* : la variable vaut 2.
#[test]
fn the_lost_mission_refused_replays() {
    mission_scene("mis_time_no", 2);
}

/// La mission refusée (la pièce demandée manque) : `SubjectBattle` mode 1 rend 0, le guide le
/// dit, aucun combat.
#[test]
fn the_refused_mission_replays() {
    let dir = "traces/teleport/mis_gun_refused/releve";
    let Some((field, tours, _)) = start(dir) else {
        return;
    };
    match replay_with_returns(dir, None, field, &tours) {
        Ok((n, f)) => {
            assert_eq!(f.leaving, None, "aucune sortie de la carte");
            eprintln!("{dir} : {n} tours identiques au jeu");
        }
        Err(e) => panic!("{dir} : {e}"),
    }
}

/// L'après-jeu, AJ3 (jour 21, `eve_bossbattle`) : Dennis, le rival de la cour de l'école
/// (`sub093`), demande 40 sortes de guns possédées (valeur système 0x02, lue dans la partie de la
/// photo). `boss_gun` : les drapeaux des guns posés par `HADRON_POKE`, la question, le combat
/// (`BattleStart` par la routine commune, l'adversaire dans une variable), le retour et la
/// suite ; `boss_gun_refused` : la partie telle quelle, le refus, aucune sortie de la carte.
#[test]
fn the_after_game_rival_replays() {
    // Témoin croisé : les deux parties ne diffèrent que par les guns ; la valeur 0x02 aussi.
    for (name, guns) in [("boss_gun", 1), ("boss_gun_refused", 0)] {
        let path =
            crate::files::repo_root().join(format!("traces/teleport/{name}/releve/game.bin"));
        if let (Some(rom), Ok(block)) = (rom(), std::fs::read(path)) {
            assert_eq!(
                hadron_assets::system_values(rom, &block)[&2],
                guns,
                "{name} : 40 guns"
            );
        }
    }
    let dir = "traces/teleport/boss_gun/releve";
    if let Some((field, tours, _)) = start(dir) {
        assert!(
            tours.windows(2).any(|w| w[1].image - w[0].image > 100),
            "{dir} : le carnet traverse le combat"
        );
        match replay_with_returns(dir, None, field, &tours) {
            Ok((n, _)) => eprintln!("{dir} : {n} tours identiques au jeu"),
            Err(e) => panic!("{dir} : {e}"),
        }
    }
    let dir = "traces/teleport/boss_gun_refused/releve";
    if let Some((field, tours, _)) = start(dir) {
        match replay_with_returns(dir, None, field, &tours) {
            Ok((n, f)) => {
                assert_eq!(f.leaving, None, "{dir} : aucune sortie de la carte");
                eprintln!("{dir} : {n} tours identiques au jeu");
            }
            Err(e) => panic!("{dir} : {e}"),
        }
    }
}

/// Témoin : une mission gagnée rejouée avec le résultat d'une sortie par *Quit* : le guide ne
/// dit plus la même chose, la carte s'écarte du carnet.
#[test]
#[should_panic(expected = "mis_time")]
fn a_wrong_mission_result_breaks_the_scene() {
    let dir = "traces/teleport/mis_time/releve";
    let Some((field, tours, _)) = start(dir) else {
        panic!("mis_time (ROM ou relevé absents : témoin sans objet)");
    };
    if let Err(e) = replay_across(dir, None, field, &tours, &[0]) {
        panic!("{dir} : {e}");
    }
}

/// 12.5, B3 : la carte des films du concours de nettoyage (`BrushBattle`, MANB, jour 3), de part et
/// d'autre du concours : la question, `BrushBattle` (la liste `bsh010`, les variables 0x51 et
/// 0x52), la sortie `0x2E`, puis le retour avec le rang et le gain du film et la suite du script
/// (la réplique du rang, l'argent).
fn brush_scene(name: &str, rank: i32, gain: i32) {
    let dir = format!("traces/brush/{name}/shots");
    let Some((field, tours, _)) = start(&dir) else {
        return;
    };
    match replay_across(&dir, None, field, &tours, &[rank, gain]) {
        Ok((n, f)) => eprintln!(
            "{dir} : {n} tours identiques au jeu (argent final {})",
            f.scene.money
        ),
        Err(e) => panic!("{dir} : {e}"),
    }
}

#[test]
fn the_brush_contests_replay() {
    // 25 s : rang 2, 500 centimes ; 54 s : rang 1, 300 ; abandonné : 0, 0.
    brush_scene("brush-rapide", 2, 500);
    brush_scene("brush-lent", 1, 300);
    brush_scene("brush-abandon", 0, 0);
}

/// Le refus (*No* à la question) : la carte seule, sans concours.
#[test]
fn the_refused_brush_contest_replays() {
    brush_scene("brush-refus", 0, 0);
}

/// 12.5, A3 : la carte de la salle d'arcade (`sta_ac_room`, jour 10), de part et d'autre de
/// l'arcade : la question de la borne, `ArcadeRun` (la variable 0x53), la sortie `0xC`, puis le
/// retour avec le résultat `result` et l'argent des trophées `money` (centimes), et la suite du
/// script.
fn arcade_scene(name: &str, result: i32, money: i32) {
    let dir = format!("traces/teleport/{name}/releve");
    let Some((field, tours, _)) = start(&dir) else {
        return;
    };
    match replay_across(&dir, None, field, &tours, &[result, money]) {
        Ok((n, f)) => eprintln!(
            "{dir} : {n} tours identiques au jeu (argent final {})",
            f.scene.money
        ),
        Err(e) => panic!("{dir} : {e}"),
    }
}

/// Le refus à la borne, la sortie par B au choix du parcours (0), le parcours gagné (1, ses trois
/// trophées comptés deux fois : 210 $), le parcours perdu (−1).
///
/// Pas de témoin possible ici : au jour 10, le script de la borne ne lit ni son résultat ni
/// l'argent (un résultat faux rejoue pareil, essayé) ; ce juge ne prouve donc que la sortie
/// `0xC` et la reprise de la carte. Le résultat et l'argent sont jugés par `arcade::` (A2).
#[test]
fn the_arcade_scenes_replay() {
    arcade_scene("arcade_no", 0, 0);
    arcade_scene("arcade_back", 0, 0);
    arcade_scene("arcade_win", 1, 21_000);
    arcade_scene("arcade_lost", -1, 0);
}

/// 12.5, la survie : la carte du commissariat (`police_ent`, jour 21), de part et d'autre de la
/// série : la question du policier, la porte, `SurvivalBattle` (les variables 0x59, 0x5A, 0x5B),
/// la sortie `0x30`, puis le retour avec ce que la série rend (`returned` : résultat,
/// récompense, victoires, argent ajouté à la partie), le héros qui ressort et le commentaire du
/// policier selon les victoires.
fn survive_scene(name: &str, returned: [i32; 4]) {
    let dir = format!("traces/teleport/{name}/fight");
    let Some((field, tours, _)) = start(&dir) else {
        return;
    };
    match replay_across(&dir, None, field, &tours, &returned) {
        Ok((n, f)) => eprintln!(
            "{dir} : {n} tours identiques au jeu (argent final {})",
            f.scene.money
        ),
        Err(e) => panic!("{dir} : {e}"),
    }
}

/// L'abandon au premier palier, la défaite au premier combat (le résultat 2), trois victoires
/// puis l'abandon (leurs gains : 4,50 $, 6,50 $ et 4,08 $).
#[test]
fn the_survival_scenes_replay() {
    survive_scene("surv_quit", [0, 0, 0, 0]);
    survive_scene("surv_lost", [2, 0, 0, 0]);
    survive_scene("surv_win", [0, 0, 3, 1508]);
}

/// Témoin : la série perdue revenue avec une victoire : le policier dit autre chose (le script
/// lit la variable des victoires).
#[test]
#[should_panic(expected = "surv_lost")]
fn a_wrong_survival_result_breaks_the_scene() {
    if rom().is_none() || start("traces/teleport/surv_lost/fight").is_none() {
        panic!("surv_lost (ROM ou relevé absents : témoin sans objet)");
    }
    survive_scene("surv_lost", [2, 0, 1, 0]);
}

/// Témoin : le concours rapide revenu avec le rang et le gain du lent : la suite du script
/// s'écarte du jeu (le juge voit bien ce que le concours a posé).
#[test]
#[should_panic(expected = "brush-rapide")]
fn a_wrong_brush_result_breaks_the_scene() {
    if start("traces/brush/brush-rapide/shots").is_none() {
        panic!("brush-rapide (ROM ou relevé absents : témoin sans objet)");
    }
    brush_scene("brush-rapide", 1, 300);
}

/// Les scènes des films de l'histoire (12.6, F), la carte identique au jeu, rangée puis reprise
/// à chaque combat et film : le jour 7 (`neo_labo_A` : la question, un combat, le film n° 3 à
/// gestes) et le jour 9 (`all_map001`, par le vrai chemin : l'arrivée, le hors-la-loi et son
/// combat, la rue, le film n° 6, le combat de rue), le jour 18 (le combat de boss : au retour,
/// les sprites reliés comme au chargement, l'homonyme de `boss` sans son nom d'avant, donc sans
/// vitesse fixe), le générique et « à suivre ». `HADRON_SCENE=<nom>` : une seule scène.
#[test]
fn the_story_film_scenes_replay() {
    let only = std::env::var("HADRON_SCENE").ok();
    let names = [
        "movie7",
        "movie9",
        "movie18",
        "credits19",
        "tobe21_no",
        "tobe21_yes",
    ];
    for name in names {
        if only.as_ref().is_some_and(|o| o != name) {
            continue;
        }
        let dir = format!("traces/teleport/{name}/releve");
        let Some((field, tours, _)) = start(&dir) else {
            continue;
        };
        match replay_with_returns(&dir, None, field, &tours) {
            Ok((n, _)) => eprintln!("{dir} : {n} tours identiques au jeu"),
            Err(e) => panic!("{dir} : {e}"),
        }
    }
}

/// L'après-jeu (Phase 12, reste 2) : *Story* sur la partie d'état 2 écrite par « à suivre »
/// (`traces/afterplay/after21.sav`, relevé depuis l'allumage, `after_look.keys`, carnet
/// `story_film.lua` → `traces/afterplay/after_look/film/`) : la carte reprise d'après le bloc
/// relu (`start_map`, comme `resumed_map`), le générateur semé par `Main`, le premier dessin
/// (`come_back`), puis chaque tour contre le carnet : le script de la chambre reprend après
/// l'écran. `block` : un autre bloc de partie à la place de celui de la puce. Rend le nombre de
/// tours identiques, ou l'écart.
fn after_game_replay(block: Option<Vec<u8>>) -> Option<Result<usize, String>> {
    let dir = "traces/afterplay/after_look/film";
    let (rom, text) = (rom()?, trace(format!("{dir}/map_film.log"))?);
    let bytes =
        std::fs::read(crate::files::repo_root().join("traces/afterplay/after21.sav")).ok()?;
    let mut save =
        hadron_assets::complete_save(rom, hadron_formats::read_save(&bytes).expect("puce"))
            .expect("puce complétée");
    if let Some(block) = block {
        save.game = Some(hadron_formats::GameBlock::from_bytes(&block).expect("bloc"));
    }
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let block = save.game.as_ref().expect("bloc").to_bytes();
    let mut field = hadron_assets::start_map(rom, &block, &saved.player.0)
        .expect("carte")
        .field;
    field.scene.token = 60;
    field.scene.money = i32::from_le_bytes([block[0x18], block[0x19], block[0x1A], block[0x1B]]);
    field.scene.dirt = hadron_assets::owned_dirt(&block);
    let tours = crate::map_walk::tours(&text);
    // La graine de `Main` après le titre (`rand_seed.lua`, relevé `after_look/seed`).
    field.rand = hadron_sim::Rand::from_seed(0x0095_8A6D);
    field.come_back(tours[0].keys, 2);
    if let Err(e) = compare(&field, &tours[0], &tours[0]) {
        return Some(Err(format!("premier dessin : {e}")));
    }
    Some(replay_with_returns(dir, None, field, &tours).map(|(n, _)| n))
}

#[test]
fn the_after_game_resumes_like_the_game() {
    match after_game_replay(None) {
        Some(Ok(n)) => eprintln!("après-jeu : {n} tours identiques au jeu"),
        Some(Err(e)) => panic!("après-jeu : {e}"),
        None => eprintln!("relevé de l'après-jeu absent : test ignoré."),
    }
}

/// « À suivre », *Yes* (relevé `tobe21_yes`) : la carte rejouée jusqu'à son départ vers l'écran
/// (`GameFlowLoop`, état 0x14), puis rangée comme `AdvDirectorRun` (`AdvDirectorStateStore`,
/// l'état du directeur du moment) par-dessus la partie que le jeu a écrite sur la puce (copie de
/// la puce du relevé, `cfg3/saveram`) : chaque octet que nous rangeons (la carte, les
/// personnages, le lecteur du script) doit être celui du jeu. Les champs que nous ne rangeons
/// pas (les 5 objets, les noms et les trajets imposés des personnages, l'étiquette des
/// répliques) restent ceux du jeu.
#[test]
fn the_to_be_continued_block_matches_the_game() {
    let dir = "traces/teleport/tobe21_yes/releve";
    let root = crate::files::repo_root().join("traces/teleport/tobe21_yes");
    let (Some((field, tours, _)), Ok(chip)) = (
        start(dir),
        std::fs::read(root.join("cfg3/saveram/Custom Robo Arena (USA).SaveRAM")),
    ) else {
        return;
    };
    let (_, field) =
        replay_with_returns(dir, None, field, &tours).expect("la carte jusqu'à l'écran");
    assert_eq!(field.leaving, Some(hadron_sim::adventure::TO_BE_CONTINUED));
    let game = &chip[0x200..0x200 + 0x56B8];
    let mut block = game.to_vec();
    hadron_assets::store_map_state(&mut block, &field, field.state);
    block[0x14..0x18].copy_from_slice(&2i32.to_le_bytes());
    let differs: Vec<usize> = (0x28..0x56B4).filter(|&k| block[k] != game[k]).collect();
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for k in differs {
        match ranges.last_mut() {
            Some(r) if r.1 + 1 == k => r.1 = k,
            _ => ranges.push((k, k)),
        }
    }
    let shown: Vec<String> = ranges
        .iter()
        .map(|(a, b)| format!("{a:#X}..={b:#X}"))
        .collect();
    assert!(shown.is_empty(), "octets différents du jeu : {shown:?}");
    // Rangé dans un bloc vierge : chaque champ écrit (rien n'est oublié).
    let mut blank = vec![0u8; 0x56B8];
    hadron_assets::store_map_state(&mut blank, &field, field.state);
    assert_eq!(
        crate::common::stored::stored_gaps(&blank, game, false),
        [""; 0],
        "rangé dans un bloc vierge"
    );
    // La boucle entière : notre partie (la photo de départ, notre carte rangée, l'état 2), relue
    // par Story, reprend l'après-jeu comme celle du jeu.
    let mut ours = std::fs::read(root.join("releve/game.bin")).expect("photo");
    hadron_assets::store_map_state(&mut ours, &field, field.state);
    ours[0x14..0x18].copy_from_slice(&2i32.to_le_bytes());
    match after_game_replay(Some(ours)) {
        Some(Ok(n)) => eprintln!("notre partie : l'après-jeu, {n} tours identiques au jeu"),
        Some(Err(e)) => panic!("notre partie, l'après-jeu : {e}"),
        None => {}
    }
}

/// L'après-jeu, AJ3 : les octets du bloc de partie qui remplissent **au plus juste** la condition
/// d'un rival (`HADRON_COND=0x03`, la valeur système), pour `HADRON_POKE` : les drapeaux des pièces
/// posés ligne par ligne (3 : possédée ; 7 : utilisée aussi), les sujets gagnés un par un,
/// jusqu'à ce que notre calcul (`system_values`) voie la condition remplie ; partie de départ :
/// celle des relevés téléportés au jour 21. Les conditions sur les variables (0x20, les films)
/// passent par `HADRON_VARS`.
#[test]
#[ignore = "outil des relevés de l'après-jeu"]
fn a_rival_poke() {
    // Sans condition (`HADRON_COND` absente) : la pièce de `HADRON_OWN` seule (AJ4 : l'objet
    // `ITM15` qui ouvre la porte du sous-sol).
    let cond = std::env::var("HADRON_COND").ok();
    let own = std::env::var("HADRON_OWN").ok();
    if cond.is_none() && own.is_none() {
        return;
    }
    let Some(rom) = rom() else {
        return;
    };
    let path = crate::files::repo_root().join("traces/teleport/boss_gun_refused/releve/game.bin");
    let base = std::fs::read(path).expect("partie du jour 21");
    let mut block = base.clone();
    if let Some(cond) = cond {
        let cond = u16::from_str_radix(cond.trim_start_matches("0x"), 16).expect("condition");
        let done = |b: &[u8]| hadron_assets::system_values(rom, b).get(&cond) == Some(&1);
        assert!(!done(&block), "0x{cond:X} déjà remplie");
        // (genre, drapeaux) des conditions de pièces : possédées 0x02 à 0x08, utilisées 0x0B à 0x0F.
        let parts: Option<(u32, u8)> = match cond {
            2 => Some((8, 3)),
            3 => Some((11, 3)),
            4 => Some((5, 3)),
            5 => Some((10, 3)),
            6 => Some((9, 3)),
            7 => Some((12, 3)),
            8 => Some((13, 3)),
            0xB => Some((9, 7)),
            0xC => Some((8, 7)),
            0xD => Some((10, 7)),
            0xE => Some((11, 7)),
            0xF => Some((5, 7)),
            _ => None,
        };
        let word =
            |b: &mut [u8], at: usize, v: i32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        match (cond, parts) {
            (_, Some((genre, bits))) => {
                let at = hadron_assets::owned_flags_at(genre).expect("table");
                for k in 0..0x40 {
                    if done(&block) {
                        break;
                    }
                    block[at + k] |= bits;
                }
            }
            // Les sujets gagnés (bit 2 de leur octet, bloc + 0x2E88), un par un.
            (0xA | 0x12, None) => {
                for row in 0..80 {
                    if done(&block) {
                        break;
                    }
                    block[0x2E88 + row] |= 2;
                }
            }
            (0x10, None) => word(&mut block, 0xB1C, 380),
            (0x11, None) => word(&mut block, 0x18, 50_000),
            (0x13, None) => {
                for exp in (0..=9999).step_by(10) {
                    word(&mut block, 0x1C, exp);
                    if done(&block) {
                        break;
                    }
                }
            }
            (0x15 | 0x16, None) => block[0x2EEC + 1] |= if cond == 0x15 { 4 } else { 8 },
            // AJ4, le sous-sol : les pièces illégales (attribut 8 du catalogue) des genres du Robo,
            // possédées (0x17, 0x19) ou utilisées aussi (0x18, 0x1A), ligne par ligne.
            (0x17..=0x1A, None) => {
                let bits = if cond % 2 == 1 { 3 } else { 7 };
                'all: for genre in [5, 8, 9, 10, 11] {
                    let at = hadron_assets::owned_flags_at(genre).expect("table");
                    let (_, lines) = hadron_assets::genre_catalog(genre).expect("catalogue");
                    for k in 0..lines {
                        if done(&block) {
                            break 'all;
                        }
                        if hadron_assets::catalog_attr(rom, genre, k) & 8 != 0 {
                            block[at + k] |= bits;
                        }
                    }
                }
            }
            _ => panic!("condition 0x{cond:X} : pas dans le bloc"),
        }
        assert!(done(&block), "0x{cond:X} non remplie");
    }
    // `HADRON_OWN=5:SP_14` : une pièce nommée possédée en plus (genre:nom ; l'AIRS de MUSOH) ;
    // pour les dioramas et les objets (13, 14), son nombre aussi (`PartGive` mode 2 le lit).
    if let Some(own) = own {
        let (genre, name) = own.split_once(':').expect("genre:nom");
        let genre: u32 = genre.parse().expect("genre");
        let at = hadron_assets::owned_flags_at(genre).expect("table");
        let k = hadron_assets::catalog_line(rom, genre, name).expect("pièce du catalogue");
        block[at + k] |= 3;
        let counts = match genre {
            13 => Some(0x3E),
            14 => Some(0x1E),
            _ => None,
        };
        if let Some(c) = counts {
            block[at + c + k] = block[at + c + k].max(1);
        }
    }
    let poke: Vec<String> = (0..block.len())
        .filter(|&i| block[i] != base[i])
        .map(|i| format!("{i:X}={:02X}", block[i]))
        .collect();
    println!("POKE={}", poke.join(","));
}

/// Diagnostic (AJ6) : les personnages de la carte n° `HADRON_MAP` au jour de la partie de départ
/// des rivaux, après son chargement : n° de script, n° du tableau (`talk #n`), nom, pieds.
#[test]
#[ignore = "diagnostic : HADRON_MAP=<n°>"]
fn a_map_cast() {
    let (Some(rom), Ok(id)) = (rom(), std::env::var("HADRON_MAP")) else {
        return;
    };
    let mut block = std::fs::read(crate::files::repo_root().join(crate::common::rivals::BASE_GAME))
        .expect("partie");
    // `HADRON_POKE=316C=01,…` : des octets du bloc changés, comme `teleport.lua`.
    for poke in std::env::var("HADRON_POKE").unwrap_or_default().split(',') {
        if let Some((at, v)) = poke.split_once('=') {
            let at = usize::from_str_radix(at, 16).expect("place");
            block[at] = u8::from_str_radix(v, 16).expect("octet");
        }
    }
    let table = hadron_assets::map_table(rom).expect("table");
    let id: usize = id.parse().expect("n°");
    let mut field = hadron_assets::enter_map(
        rom,
        &table,
        id,
        &block,
        "HERO",
        None,
        hadron_sim::Rand::from_seed(0),
    )
    .expect("carte");
    for _ in 0..30 {
        field.tour(0, 0);
    }
    let program = field.scene.program.as_ref().expect("programme");
    for (script, &i) in program.actors.iter().enumerate() {
        if let Some(a) = field
            .actors
            .get(usize::from(i))
            .filter(|a| a.present && script > 0)
        {
            println!(
                "script 0x{script:02X} #{i} {} ({}, {})",
                a.name,
                a.x >> 15,
                a.y >> 15
            );
        }
    }
}

/// AJ3 : chaque rival (`common::rivals::RIVALS`), comme Dennis : le refus sans sortie de la
/// carte, l'acceptation à travers son combat ; chaque carnet rejoué tour par tour, commandes
/// comprises.
#[test]
fn the_after_game_rivals_replay() {
    for name in crate::common::rivals::RIVALS {
        let dir = format!("traces/teleport/rival_{name}_no/releve");
        if let Some((field, tours, _)) = start(&dir) {
            match replay_with_returns(&dir, None, field, &tours) {
                Ok((n, f)) => {
                    assert_eq!(f.leaving, None, "{dir} : aucune sortie de la carte");
                    eprintln!("{dir} : {n} tours identiques au jeu");
                }
                Err(e) => panic!("{dir} : {e}"),
            }
        }
        let dir = format!("traces/teleport/rival_{name}_yes/releve");
        if let Some((field, tours, _)) = start(&dir) {
            assert!(
                crate::common::rivals::NO_FIGHT.contains(&name)
                    || tours.windows(2).any(|w| w[1].image - w[0].image > 100),
                "{dir} : le carnet traverse le combat"
            );
            match replay_with_returns(&dir, None, field, &tours) {
                Ok((n, _)) => eprintln!("{dir} : {n} tours identiques au jeu"),
                Err(e) => panic!("{dir} : {e}"),
            }
        }
    }
}
