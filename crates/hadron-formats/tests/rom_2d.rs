//! Les formats 2D (NCLR, NCGR, NSCR, NCER, NANR, NMCR, NMAR) sur **tous** les fichiers de la
//! ROM USA.
//!
//! On ouvre les enveloppes comme `hadron formats` (LZ10, archives NARC, emboîtées), on lit
//! chaque fichier 2D, on vérifie quelques cohérences et on imprime l'inventaire
//! (`cargo test -p hadron-formats --test tests rom_2d:: -- --nocapture`). Sans ROM, le test
//! l'annonce et s'arrête.

use std::collections::BTreeMap;
use std::fmt::Debug;

use hadron_formats::{
    CharFormat, ColorDepth, ElementKind, FrameElement, ObjMapping, PlayMode, ScreenFormat,
    Sequence, list_blocks, read_animation_bank, read_cell_bank, read_multi_cell_animation_bank,
    read_multi_cell_bank, read_palette, read_screen, read_tiles,
};
use hadron_rom::{LZ10_MAGIC, NARC_MAGIC, Narc, decompress_lz10_strict};

use crate::files::rom;

/// Un fichier en clair : (chemin, dossier qui le contient, octets).
struct Found {
    path: String,
    /// L'archive ou le dossier d'origine : sert à comparer les fichiers d'un même ensemble.
    group: String,
    data: Vec<u8>,
}

/// Ouvre les enveloppes et range les fichiers dont la signature commence par `R`
/// (les signatures 2D sont écrites à l'envers : `RLCN`, `RGCN`…).
fn collect(data: &[u8], path: &str, group: &str, depth: usize, out: &mut Vec<Found>) {
    if depth < 4 {
        if data.first() == Some(&LZ10_MAGIC)
            && let Ok(plain) = decompress_lz10_strict(data)
        {
            collect(&plain, path, group, depth + 1, out);
            return;
        }
        if data.starts_with(NARC_MAGIC)
            && let Ok(narc) = Narc::from_bytes(data.to_vec())
        {
            for inner in narc.files() {
                let inner_path = format!("{path}/{}", inner.path);
                collect(inner.data, &inner_path, path, depth + 1, out);
            }
            return;
        }
    }
    if matches!(
        data.get(..4),
        Some(b"RLCN" | b"RGCN" | b"RCSN" | b"RECN" | b"RNAN" | b"RAMN" | b"RCMN")
    ) {
        out.push(Found {
            path: path.to_owned(),
            group: group.to_owned(),
            data: data.to_vec(),
        });
    }
}

/// Une séquence en boucle (modes 2 et 4) qui a une page de durée nulle : le pas de temps nul
/// qu'`AnimCellLoop` refait après la boucle la tournerait (`hadron_sim::cell_anim`, qui ne le
/// refait pas). Aucune dans CRA, NANR comme NMAR `[CRA][CONFIRMÉ, ce test]`.
fn looped_with_a_zero_page(s: &Sequence) -> bool {
    matches!(s.play_mode, PlayMode::ForwardLoop | PlayMode::PingPongLoop)
        && s.frames.iter().any(|f| f.duration == 0)
}

/// Le nom d'un chemin sans dossier ni extension : `a/b/cell2.NCER` → `cell2`.
fn stem(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.split('.').next().unwrap_or(name).to_owned()
}

/// Les étiquettes d'un NCER et du NANR de même nom, quand ils existent.
type LabelPair = (Option<Vec<String>>, Option<Vec<String>>);

/// Compteur : clé lisible → nombre.
#[derive(Default)]
struct Tally(BTreeMap<String, usize>);

impl Tally {
    fn add(&mut self, key: impl Debug) {
        *self.0.entry(format!("{key:?}")).or_default() += 1;
    }
    fn line(&self) -> String {
        self.0
            .iter()
            .map(|(k, n)| format!("{k} ×{n}"))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

#[test]
fn every_2d_file_reads() {
    let Some(rom) = rom() else {
        return;
    };
    let mut found = Vec::new();
    for file in rom.files() {
        let dir = file.path.rsplit_once('/').map_or("", |(d, _)| d);
        collect(file.data, file.path, dir, 0, &mut found);
    }

    let mut errors = Vec::new();
    let mut kinds = Tally::default();
    let mut versions = Tally::default();
    let mut blocks = Tally::default();
    // NCLR
    let (mut nclr_depth, mut nclr_ext, mut nclr_colors) =
        (Tally::default(), Tally::default(), Tally::default());
    // NCGR
    let (mut ncgr_kind, mut ncgr_mapping, mut ncgr_dims, mut ncgr_format_word) = (
        Tally::default(),
        Tally::default(),
        Tally::default(),
        Tally::default(),
    );
    // NSCR
    let (mut nscr_kind, mut nscr_size) = (Tally::default(), Tally::default());
    // NCER
    let (mut ncer_mapping, mut obj_sizes, mut obj_flags) =
        (Tally::default(), Tally::default(), Tally::default());
    let (mut cells, mut objs, mut labelled_banks) = (0, 0, 0);
    // Étiquettes (LABL) : NCER et NANR rangés par (groupe, nom sans extension).
    let mut labels: BTreeMap<(String, String), LabelPair> = BTreeMap::new();
    let mut label_counts = Tally::default();
    // NANR
    let (mut nanr_kind, mut nanr_mode) = (Tally::default(), Tally::default());
    let (mut sequences, mut frames) = (0, 0);
    // Ensembles : NSCR dont la plus grande tuile ne tient dans aucun NCGR du même groupe.
    let mut tiles_by_group: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut screens_by_group: BTreeMap<String, Vec<(String, usize)>> = BTreeMap::new();
    let mut ncgr_ncer_mapping = Tally::default();
    let mut groups_mapping: BTreeMap<String, (Vec<u32>, Vec<u32>)> = BTreeMap::new();

    for f in &found {
        match list_blocks(&f.data) {
            Ok((magic, names)) => {
                kinds.add(&magic);
                blocks.add(format!("{magic}: {}", names.join("+")));
            }
            Err(e) => {
                errors.push(format!("{} : {e}", f.path));
                continue;
            }
        }
        let version = u16::from_le_bytes([f.data[6], f.data[7]]);
        versions.add(format!(
            "{} {version:#06X}",
            String::from_utf8_lossy(&f.data[..4])
        ));

        let result: Result<(), hadron_formats::FormatError> = (|| {
            match &f.data[..4] {
                b"RLCN" => {
                    let p = read_palette(&f.data)?;
                    nclr_depth.add(p.depth);
                    nclr_ext.add(format!(
                        "étendu={} pcmp={} tronqué={}",
                        p.extended,
                        p.slots.is_some(),
                        p.colors.len() * 2 < p.declared_bytes as usize
                    ));
                    nclr_colors.add(p.colors.len());
                }
                b"RGCN" => {
                    let t = read_tiles(&f.data)?;
                    ncgr_kind.add((t.depth, t.format));
                    ncgr_mapping.add((t.mapping_word, t.obj_mapping()));
                    ncgr_dims.add(match (t.width, t.height) {
                        (Some(w), Some(h)) => format!("{w}×{h} tuiles"),
                        _ => "inconnues".to_owned(),
                    });
                    ncgr_format_word.add(format!(
                        "{:#X} cpos={}",
                        t.format_word,
                        t.position.is_some()
                    ));
                    // Les dimensions données couvrent exactement les pixels.
                    if let (Some(w), Some(h), CharFormat::Tiled) = (t.width, t.height, t.format) {
                        let expected = usize::from(w) * usize::from(h) * t.depth.tile_bytes();
                        assert_eq!(expected, t.data.len(), "{} : dimensions", f.path);
                    }
                    tiles_by_group
                        .entry(f.group.clone())
                        .or_default()
                        .push(t.tile_count());
                    groups_mapping
                        .entry(f.group.clone())
                        .or_default()
                        .0
                        .push(t.mapping_word);
                }
                b"RCSN" => {
                    let s = read_screen(&f.data)?;
                    nscr_kind.add((s.depth, s.extended_palettes, s.format));
                    nscr_size.add(format!("{}×{}", s.width, s.height));
                    // Une entrée par case, ni plus ni moins.
                    assert_eq!(
                        s.entries.len(),
                        s.columns() * s.rows(),
                        "{} : nombre d'entrées",
                        f.path
                    );
                    let max_tile = (0..s.rows())
                        .flat_map(|r| (0..s.columns()).map(move |c| (c, r)))
                        .filter_map(|(c, r)| s.entry(c, r))
                        .map(|e| usize::from(e.tile))
                        .max()
                        .unwrap_or(0);
                    if s.format == ScreenFormat::Affine {
                        assert_eq!(s.depth, ColorDepth::Bpp8, "{} : affine", f.path);
                    }
                    screens_by_group
                        .entry(f.group.clone())
                        .or_default()
                        .push((f.path.clone(), max_tile));
                }
                b"RECN" => {
                    let b = read_cell_bank(&f.data)?;
                    ncer_mapping.add((b.mapping, b.cells.iter().any(|c| c.bounds.is_some())));
                    if !b.labels.is_empty() {
                        labelled_banks += 1;
                    }
                    label_counts.add(if b.labels.len() == b.cells.len() {
                        "autant que de cellules"
                    } else {
                        "pas autant que de cellules"
                    });
                    labels
                        .entry((f.group.clone(), stem(&f.path)))
                        .or_default()
                        .0 = Some(b.labels.clone());
                    cells += b.cells.len();
                    for cell in &b.cells {
                        for o in &cell.objs {
                            objs += 1;
                            obj_sizes.add(o.size());
                            obj_flags.add(format!(
                                "{:?}{}{}{}",
                                o.mode(),
                                if o.affine() { " affine" } else { "" },
                                if o.colors_256() { " 256c" } else { "" },
                                if o.bit9() { " bit9" } else { "" },
                            ));
                        }
                    }
                    groups_mapping
                        .entry(f.group.clone())
                        .or_default()
                        .1
                        .push(b.mapping_word);
                }
                b"RNAN" => {
                    let a = read_animation_bank(&f.data)?;
                    labels
                        .entry((f.group.clone(), stem(&f.path)))
                        .or_default()
                        .1 = Some(a.labels.clone());
                    for s in &a.sequences {
                        sequences += 1;
                        frames += s.frames.len();
                        nanr_kind.add((s.kind, s.element));
                        nanr_mode.add(s.play_mode);
                        assert!(
                            !looped_with_a_zero_page(s),
                            "{} : page de durée nulle dans une boucle",
                            f.path
                        );
                        // Chaque image clé porte bien l'élément annoncé par sa séquence.
                        for fr in &s.frames {
                            let ok = matches!(
                                (s.element, fr.element),
                                (ElementKind::Index, FrameElement::Index { .. })
                                    | (ElementKind::Srt, FrameElement::Srt { .. })
                                    | (ElementKind::Translation, FrameElement::Translation { .. })
                            );
                            assert!(ok, "{} : élément", f.path);
                        }
                    }
                }
                _ => {} // NMCR, NMAR : lus par `every_multi_cell_links`.
            }
            Ok(())
        })();
        if let Err(e) = result {
            errors.push(format!("{} : {e}", f.path));
        }
    }

    // Cohérence des ensembles : la plus grande tuile d'une carte existe dans un NCGR voisin.
    let (mut fitting, mut not_fitting) = (0, Vec::new());
    for (group, screens) in &screens_by_group {
        let biggest = tiles_by_group
            .get(group)
            .and_then(|t| t.iter().max().copied())
            .unwrap_or(0);
        for (path, max_tile) in screens {
            if *max_tile < biggest {
                fitting += 1;
            } else {
                not_fitting.push(format!("{path} (tuile {max_tile}, {biggest} au plus)"));
            }
        }
    }
    // Mappage des sprites : chaque NCER a-t-il, dans son groupe, un NCGR de même mappage ?
    // (mot NCER 0 à 3 = 1D, écart 32 << n ; 4 = 2D ; mot NCGR = bits de DISPCNT).
    let mut odd_groups = Vec::new();
    for (group, (ncgr, ncer)) in &groups_mapping {
        for &a in ncer {
            let wanted = match a {
                4 => ObjMapping::TwoD,
                n => ObjMapping::OneD { boundary: 32 << n },
            };
            let same = ncgr.iter().any(|&g| ObjMapping::from_word(g) == wanted);
            if !same {
                odd_groups.push(format!("{group} (NCER {a}, NCGR {ncgr:X?})"));
            }
            ncgr_ncer_mapping.add(if same {
                "même mappage"
            } else {
                "aucun NCGR du même mappage"
            });
        }
    }

    println!("{} fichiers 2D", found.len());
    println!("signatures : {}", kinds.line());
    println!("versions   : {}", versions.line());
    println!("blocs      : {}", blocks.line());
    println!("NCLR profondeur : {}", nclr_depth.line());
    println!("NCLR drapeaux   : {}", nclr_ext.line());
    println!("NCLR couleurs   : {}", nclr_colors.line());
    println!("NCGR sortes     : {}", ncgr_kind.line());
    println!("NCGR mappage    : {}", ncgr_mapping.line());
    println!("NCGR dimensions : {}", ncgr_dims.line());
    println!("NCGR mot format : {}", ncgr_format_word.line());
    println!("NSCR sortes     : {}", nscr_kind.line());
    println!("NSCR tailles    : {}", nscr_size.line());
    println!("NSCR cohérents  : {fitting}, sans NCGR assez grand : {not_fitting:?}");
    println!(
        "NCER : {cells} cellules, {objs} OBJ, {labelled_banks} fichiers nommés (LABL) ; mappage (rectangle) : {}",
        ncer_mapping.line()
    );
    let mut same_labels = Tally::default();
    for (ncer, nanr) in labels.values() {
        if let (Some(c), Some(a)) = (ncer, nanr) {
            same_labels.add(if c == a { "identiques" } else { "différentes" });
        }
    }
    println!("NCER LABL       : {}", label_counts.line());
    println!("LABL NCER / NANR de même nom : {}", same_labels.line());
    println!("OBJ tailles     : {}", obj_sizes.line());
    println!("OBJ sortes      : {}", obj_flags.line());
    println!("NCER contre NCGR voisins : {}", ncgr_ncer_mapping.line());
    println!("  sans NCGR du même mappage : {odd_groups:?}");
    println!("NANR : {sequences} séquences, {frames} images clés");
    println!("NANR sortes     : {}", nanr_kind.line());
    println!("NANR lecture    : {}", nanr_mode.line());
    println!("erreurs : {}", errors.len());
    for e in errors.iter().take(30) {
        println!("  {e}");
    }
    assert!(errors.is_empty(), "{} fichiers illisibles", errors.len());
    // L'inventaire de la ROM USA, relevé le 2026-11-19 : un changement ici veut dire que la
    // lecture a changé.
    let expected = [
        ("NCLR", 861),
        ("NCGR", 980),
        ("NSCR", 734),
        ("NCER", 661),
        ("NANR", 592),
        ("NMCR", 238),
        ("NMAR", 238),
    ];
    for (magic, count) in expected {
        assert_eq!(kinds.0.get(&format!("{magic:?}")), Some(&count), "{magic}");
    }
    assert!(
        not_fitting.is_empty(),
        "cartes sans tuiles assez nombreuses"
    );
}

/// Les multicellules (NMCR) et leurs animations (NMAR) : chacune se lit, et chaque renvoi
/// tombe juste dans son archive (`portrait/*.lz`, et une de `scenario/`) : un nœud vers une
/// séquence du NANR, une image clé du NMAR vers une multicellule du NMCR (EXP-067).
#[test]
fn every_multi_cell_links() {
    let Some(rom) = rom() else {
        return;
    };
    let mut found = Vec::new();
    for file in rom.files() {
        let dir = file.path.rsplit_once('/').map_or("", |(d, _)| d);
        collect(file.data, file.path, dir, 0, &mut found);
    }
    // Les fichiers de chaque archive, rangés par signature (telle qu'écrite : `RCMN`…).
    let mut groups: BTreeMap<&str, BTreeMap<&[u8], Vec<&Found>>> = BTreeMap::new();
    for f in &found {
        groups
            .entry(&f.group)
            .or_default()
            .entry(&f.data[..4])
            .or_default()
            .push(f);
    }

    let (mut archives, mut portraits, mut multi_cells, mut nodes) = (0, 0, 0, 0);
    let (mut attributes, mut node_counts, mut durations) =
        (Tally::default(), Tally::default(), Tally::default());
    for (group, kinds) in &groups {
        let Some(nmcr) = kinds.get(&b"RCMN"[..]) else {
            continue;
        };
        archives += 1;
        if group.starts_with("portrait/") {
            portraits += 1;
        }
        // Un seul exemplaire de chaque fichier par archive dans CRA.
        let one = |magic: &[u8]| {
            let list = &kinds[magic];
            assert_eq!(list.len(), 1, "{group} : un seul {magic:?}");
            list[0]
        };
        let bank = read_multi_cell_bank(&nmcr[0].data).expect(group);
        assert_eq!(nmcr.len(), 1, "{group} : un seul NMCR");
        let cell_anims = read_animation_bank(&one(b"RNAN").data).expect(group);
        let anim = read_multi_cell_animation_bank(&one(b"RAMN").data).expect(group);
        for mc in &bank.multi_cells {
            multi_cells += 1;
            node_counts.add(mc.nodes.len());
            for node in &mc.nodes {
                nodes += 1;
                attributes.add(format!("{:#04X}", node.attributes & 0xFF));
                // Le nœud renvoie à une séquence qui existe dans le NANR voisin…
                assert!(
                    usize::from(node.sequence) < cell_anims.sequences.len(),
                    "{group} : séquence {}",
                    node.sequence
                );
                // … et à une animation de cellules comptée par sa multicellule.
                assert!(
                    u16::from(node.cell_animation()) < mc.cell_animation_count,
                    "{group} : animation de cellules {}",
                    node.cell_animation()
                );
            }
        }
        for s in &anim.sequences {
            // Une animation de multicellules (genre 2), chaque image vers une multicellule.
            assert_eq!(s.kind, 2, "{group} : genre");
            assert!(
                !looped_with_a_zero_page(s),
                "{group} : page de durée nulle dans une boucle"
            );
            for fr in &s.frames {
                durations.add(fr.duration);
                assert!(
                    usize::from(fr.element.cell()) < bank.multi_cells.len(),
                    "{group} : multicellule {}",
                    fr.element.cell()
                );
            }
        }
    }
    println!(
        "{archives} archives à multicellules ({portraits} dans portrait/) : \
         {multi_cells} multicellules, {nodes} nœuds"
    );
    println!("nœuds par multicellule : {}", node_counts.line());
    println!("octet faible des attributs : {}", attributes.line());
    println!("durées NMAR : {}", durations.line());
    // Relevé du 2026-11-25 (EXP-067) : 238 NMCR et 238 NMAR, tous dans une archive à eux.
    assert_eq!((archives, portraits), (238, 237));
    assert_eq!(multi_cells, 949);
}
