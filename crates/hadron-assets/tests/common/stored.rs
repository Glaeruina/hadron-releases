//! L'état rangé de la carte, comparé à celui que la console a écrit (M6-c0, lot b).

/// Les écarts (plages d'octets, nous, le jeu) entre notre état rangé, écrit dans un bloc
/// **vierge**, et celui du jeu `game` : variables d'origine, carte, portes, cellules, personnages,
/// script, palette, tangage. Passés : les restes de mémoire que le jeu n'efface pas et ne relit
/// pas (la place d'une porte absente, les pas d'un trajet au-delà de son compte, le départ d'un
/// trajet qui ne commence pas par une attente, les lettres après la fin d'un texte). `reloaded` :
/// la carte a été reprise puis rangée (le jeu y oublie l'orateur et l'interlocuteur ; sans scène
/// en cours, les zones franchies et les passages permis).
pub fn stored_gaps(ours: &[u8], game: &[u8], reloaded: bool) -> Vec<String> {
    let mut skip = vec![false; game.len()];
    if reloaded {
        skip[0x53C8] = true;
        skip[0x53FC..0x5408].fill(true);
        if game[0x538C..0x5390] == [0; 4] {
            skip[0x5354..0x5364].fill(true);
            skip[0x5390..0x5398].fill(true);
        }
    }
    for d in (0..5).map(|n| 0x3734 + 0x28 * n) {
        if game[d] == 0 {
            skip[d + 0x14..d + 0x18].fill(true);
        }
    }
    let text = |skip: &mut [bool], at: usize, max: usize| {
        let end = game[at..at + max].iter().position(|&b| b == 0);
        skip[at + end.map_or(max, |e| e + 1)..at + max].fill(true);
    };
    let count = usize::from(game[0x5348]);
    for f in (0..0x3C).map(|i| 0x38F0 + 0x6C * i) {
        if f >= 0x38F0 + 0x6C * count {
            skip[f..f + 0x6C].fill(true);
            continue;
        }
        text(&mut skip, f, 9);
        text(&mut skip, f + 9, 16);
        let steps = usize::from(game[f + 0x3D] & 0xF);
        if steps == 0 || game[f + 0x44] & 0xF == 0 {
            skip[f + 0x40..f + 0x44].fill(true);
        }
        for k in 0..10 {
            let at = f + 0x44 + 4 * k;
            if k >= steps {
                skip[at..at + 4].fill(true);
            } else if game[at] & 0xF == 1 {
                skip[at + 3] = true;
            }
        }
    }
    // Le jour : la partie, pas la carte.
    skip[0x5340..0x5344].fill(true);
    // Le groupe du tangage avant tout changement de carte (0, puis toujours 3 au repos).
    skip[0x5421] = game[0x5421] == 0;
    // L'étiquette des répliques (cherchée de nouveau à chaque réplique), l'état du jeu
    // (`0x020CEC0C`) : pas la carte.
    skip[0x53CA..0x53E2].fill(true);
    skip[0x3724..0x3728].fill(true);
    // Le dernier sujet du concours de nettoyage (`BRUSH_LAST_PICK`).
    skip[0x38EC] = true;
    for name in [0x53EC, 0x53F3] {
        text(&mut skip, name, 7);
    }
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for k in (0x3324..0x5434).filter(|&k| !skip[k] && ours[k] != game[k]) {
        match runs.last_mut() {
            Some((_, to)) if k <= *to + 2 => *to = k,
            _ => runs.push((k, k)),
        }
    }
    runs.iter()
        .map(|&(a, b)| {
            format!(
                "{a:#X} nous {:02X?} jeu {:02X?}",
                &ours[a..=b],
                &game[a..=b]
            )
        })
        .collect()
}
