//! Inventaire des matériaux de **tous** les modèles de la ROM : couleurs d'éclairage
//! (`DIF_AMB`, `SPE_EMI`), attributs de polygone (`POLYGON_ATTR`) et leur masque, et
//! présence de normales (`NORMAL`) ou de couleurs (`COLOR`) dans la géométrie.
//!
//! Lancer avec `cargo test -p hadron-formats --test tests rom_materials:: -- --nocapture` pour lire
//! le résumé, ventilé par famille de dossier. Sans ROM, le test l'annonce et s'arrête.

use std::collections::{BTreeMap, BTreeSet};

use hadron_formats::{Bgr555, Material, Model, PolygonMode, RenderCommand, read_models};
use hadron_rom::{LZ10_MAGIC, NARC_MAGIC, Narc, Rom, decompress_lz10};

use crate::files::rom;

/// Renvoie les octets en clair : décompressés s'ils commencent comme un flux LZ10 valide.
fn unwrap_lz10(data: &[u8]) -> Vec<u8> {
    if data.first() == Some(&LZ10_MAGIC)
        && let Ok(plain) = decompress_lz10(data)
    {
        return plain;
    }
    data.to_vec()
}

/// Tous les modèles de la ROM : (chemin, octets décompressés), y compris dans les NARC.
fn all_models(rom: &Rom) -> Vec<(String, Vec<u8>)> {
    let mut models = Vec::new();
    for file in rom.files() {
        let data = unwrap_lz10(file.data);
        if data.starts_with(b"BMD0") {
            models.push((file.path.to_string(), data));
        } else if data.starts_with(NARC_MAGIC)
            && let Ok(narc) = Narc::from_bytes(data)
        {
            for inner in narc.files() {
                let inner_data = unwrap_lz10(inner.data);
                if inner_data.starts_with(b"BMD0") {
                    models.push((format!("{}/{}", file.path, inner.path), inner_data));
                }
            }
        }
    }
    models
}

/// La famille d'un chemin : les deux premiers dossiers pour `model_hi/…` et `model_lo/…`
/// (`model_hi/body_parts`), le premier seulement ailleurs (`stage`, `effect`…).
fn family(path: &str) -> String {
    let mut parts = path.split('/');
    let first = parts.next().unwrap_or_default();
    match parts.next() {
        Some(second) if first.starts_with("model_") => format!("{first}/{second}"),
        _ => first.to_string(),
    }
}

/// Une couleur `BGR555` lisible : `(r, g, b)` de 0 à 31.
fn show(c: Bgr555) -> String {
    let [r, g, b] = c.channels();
    format!("({r:2},{g:2},{b:2})")
}

/// Compteurs d'une famille. `BTreeMap` (et non `HashMap`) : l'ordre d'impression est fixe.
#[derive(Default)]
struct Tally {
    models: usize,
    materials: usize,
    /// Matériaux qui allument la lumière 0, 1, 2, 3.
    lights: [usize; 4],
    /// Combinaisons de lumières (masque 0 à 15) → nombre de matériaux.
    light_masks: BTreeMap<u8, usize>,
    modes: BTreeMap<String, usize>,
    /// (envers, endroit) → nombre de matériaux.
    faces: BTreeMap<(bool, bool), usize>,
    shininess: usize,
    vertex_color: usize,
    fog: usize,
    translucent: usize,
    wireframe: usize,
    translucent_depth: usize,
    far_plane: usize,
    far_dots: usize,
    depth_equal: usize,
    polygon_ids: BTreeMap<u8, usize>,
    masks: BTreeMap<u32, usize>,
    texture_masks: BTreeMap<u32, usize>,
    flags: BTreeMap<u16, usize>,
    /// Quadruplets (diffuse, ambiante, spéculaire, émise) → nombre de matériaux.
    colors: BTreeMap<[Bgr555; 4], usize>,
    /// Modèles dont la géométrie contient au moins une normale, une couleur.
    with_normals: usize,
    with_colors: usize,
    /// Morceaux dessinés (« dessine » du programme), selon le matériau lié et la géométrie :
    /// (matériau éclairé, morceau avec normales, morceau avec couleurs) → nombre.
    draws: BTreeMap<(bool, bool, bool), usize>,
    /// Quelques morceaux dessinés sans lumière, sans normale ni couleur (modèle/morceau).
    bare_draws: Vec<String>,
}

impl Tally {
    fn add_material(&mut self, m: &Material) {
        let p = m.polygon();
        let (da, se) = (m.light.diffuse_ambient, m.light.specular_emission);
        self.materials += 1;
        for (count, on) in self.lights.iter_mut().zip(p.lights()) {
            *count += usize::from(on);
        }
        *self.light_masks.entry(p.light_mask()).or_default() += 1;
        *self.modes.entry(format!("{:?}", p.mode())).or_default() += 1;
        *self
            .faces
            .entry((p.draws_back(), p.draws_front()))
            .or_default() += 1;
        self.shininess += usize::from(se.shininess_table());
        self.vertex_color += usize::from(da.diffuse_is_vertex_color());
        self.fog += usize::from(p.fog());
        self.translucent += usize::from((1..31).contains(&p.alpha()));
        self.wireframe += usize::from(p.alpha() == 0);
        self.translucent_depth += usize::from(p.translucent_writes_depth());
        self.far_plane += usize::from(p.draws_far_plane_crossing());
        self.far_dots += usize::from(p.draws_far_dots());
        self.depth_equal += usize::from(p.depth_equal());
        *self.polygon_ids.entry(p.polygon_id()).or_default() += 1;
        *self.masks.entry(m.polygon_attr_mask).or_default() += 1;
        *self.texture_masks.entry(m.texture_params_mask).or_default() += 1;
        *self.flags.entry(m.flags).or_default() += 1;
        let colors = [da.diffuse(), da.ambient(), se.specular(), se.emission()];
        *self.colors.entry(colors).or_default() += 1;
    }

    fn add_model(&mut self, path: &str, model: &Model) {
        self.models += 1;
        let vertices = || {
            model
                .pieces
                .iter()
                .flat_map(|p| &p.primitives)
                .flat_map(|p| &p.vertices)
        };
        self.with_normals += usize::from(vertices().any(|v| v.normal.is_some()));
        self.with_colors += usize::from(vertices().any(|v| v.color.is_some()));
        for m in &model.materials {
            self.add_material(m);
        }
        // Le programme de rendu : chaque « dessine » emploie le dernier matériau lié.
        let mut bound: Option<&Material> = None;
        for command in &model.render_commands {
            match *command {
                RenderCommand::BindMaterial { material, .. } => {
                    bound = model.materials.get(usize::from(material));
                }
                RenderCommand::DrawPiece { piece } => {
                    let (Some(m), Some(piece)) = (bound, model.pieces.get(usize::from(piece)))
                    else {
                        continue;
                    };
                    let piece_vertices = || piece.primitives.iter().flat_map(|p| &p.vertices);
                    let normals = piece_vertices().any(|v| v.normal.is_some());
                    let colors = piece_vertices().any(|v| v.color.is_some());
                    let lit = m.polygon().light_mask() != 0;
                    *self.draws.entry((lit, normals, colors)).or_default() += 1;
                    if !lit && !normals && !colors && self.bare_draws.len() < 5 {
                        self.bare_draws.push(format!("{path} / {}", piece.name));
                    }
                }
                _ => {}
            }
        }
    }

    fn print(&self, name: &str, color_rows: usize) {
        eprintln!(
            "\n== {name} : {} modèles, {} matériaux",
            self.models, self.materials
        );
        eprintln!(
            "  lumières 0..3 : {:?} ; combinaisons (masque → nb) : {:?}",
            self.lights, self.light_masks
        );
        eprintln!("  modes : {:?}", self.modes);
        eprintln!("  faces (envers, endroit) → nb : {:?}", self.faces);
        eprintln!(
            "  SHININESS {} ; diffuse = couleur de sommet {} ; brouillard {} ; translucides {} ; \
             fil de fer {} ; profondeur translucide {} ; plan lointain {} ; points lointains {} ; \
             profondeur égale {}",
            self.shininess,
            self.vertex_color,
            self.fog,
            self.translucent,
            self.wireframe,
            self.translucent_depth,
            self.far_plane,
            self.far_dots,
            self.depth_equal
        );
        eprintln!("  numéros de polygone : {:?}", self.polygon_ids);
        let hex = |m: &BTreeMap<u32, usize>| {
            m.iter()
                .map(|(k, v)| format!("{k:#010X}×{v}"))
                .collect::<Vec<_>>()
                .join(" ")
        };
        eprintln!("  masques POLYGON_ATTR : {}", hex(&self.masks));
        eprintln!("  masques + 0x18 : {}", hex(&self.texture_masks));
        let flags: Vec<String> = self
            .flags
            .iter()
            .map(|(k, v)| format!("{k:#06X}×{v}"))
            .collect();
        eprintln!("  drapeaux + 0x1E : {}", flags.join(" "));
        eprintln!(
            "  modèles avec NORMAL {} ; avec COLOR {}",
            self.with_normals, self.with_colors
        );
        eprintln!(
            "  morceaux dessinés (matériau éclairé, NORMAL, COLOR) → nb : {:?}",
            self.draws
        );
        if !self.bare_draws.is_empty() {
            eprintln!("  sans lumière, NORMAL ni COLOR : {:?}", self.bare_draws);
        }
        let mut colors: Vec<_> = self.colors.iter().collect();
        colors.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        eprintln!(
            "  couleurs les plus fréquentes (diffuse, ambiante, spéculaire, émise), {} différentes :",
            colors.len()
        );
        for (c, n) in colors.iter().take(color_rows) {
            eprintln!(
                "    {} {} {} {}  ×{n}",
                show(c[0]),
                show(c[1]),
                show(c[2]),
                show(c[3])
            );
        }
    }
}

#[test]
fn material_inventory() {
    let Some(rom) = rom() else {
        return;
    };

    let mut families: BTreeMap<String, Tally> = BTreeMap::new();
    let mut total = Tally::default();
    let mut modes_seen = BTreeSet::new();
    for (path, data) in all_models(rom) {
        // `read_models` décode aussi les listes d'affichage des morceaux : une commande
        // GX inconnue (dont 0x30 à 0x34) y ferait échouer la lecture.
        for model in read_models(&data).unwrap_or_else(|e| panic!("{path} : {e}")) {
            families
                .entry(family(&path))
                .or_default()
                .add_model(&path, &model);
            total.add_model(&path, &model);
            for m in &model.materials {
                modes_seen.insert(m.polygon().mode());
                // Les bits inutilisés de chaque mot sont à 0.
                assert_eq!(m.polygon_attr & 0xC0E0_0700, 0, "{path} {}", m.name);
                assert_eq!(m.light.diffuse_ambient.0 >> 31, 0, "{path} {}", m.name);
                assert_eq!(m.light.specular_emission.0 >> 31, 0, "{path} {}", m.name);
                // `alpha()` (ancien chemin) et `polygon().alpha()` disent la même chose.
                assert_eq!(m.alpha(), m.polygon().alpha());
            }
        }
    }

    for (name, tally) in &families {
        tally.print(name, 6);
    }
    total.print("TOUT", 12);

    // Invariants relevés sur la ROM USA le 2026-11-19. Un échec ici veut dire qu'un modèle
    // emploie un réglage que le rendu n'a pas encore prévu : à regarder avant d'élargir.
    assert_eq!(total.models, 1_555, "nombre de modèles");
    assert_eq!(total.materials, 4_099, "nombre de matériaux");
    // Un seul mode : modulation (ni decal, ni toon, ni ombre).
    assert_eq!(modes_seen, BTreeSet::from([PolygonMode::Modulation]));
    // Trois combinaisons de lumières seulement : aucune, la 0 seule, les quatre.
    let masks: BTreeSet<u8> = total.light_masks.keys().copied().collect();
    assert_eq!(masks, BTreeSet::from([0, 1, 15]));
    // L'endroit est toujours dessiné ; l'envers parfois en plus.
    assert!(total.faces.keys().all(|&(_, front)| front));
    // Ni table SHININESS, ni brouillard, ni profondeur « égale » ; la diffuse est toujours
    // employée comme couleur de sommet (bit 15 de DIF_AMB).
    assert_eq!(
        (total.shininess, total.fog, total.depth_equal),
        (0, 0, 0),
        "SHININESS, brouillard, profondeur égale"
    );
    assert_eq!(total.vertex_color, total.materials, "bit 15 de DIF_AMB");
    // Les masques sont partout les mêmes : tous les champs définis de POLYGON_ATTR, et
    // tous les bits de + 0x18.
    assert_eq!(total.masks.keys().collect::<Vec<_>>(), [&0x3F1F_F8FF]);
    assert_eq!(
        total.texture_masks.keys().collect::<Vec<_>>(),
        [&0xFFFF_FFFF]
    );
    // Les drapeaux + 0x1E ont toujours les bits 6 à 12 à 1, jamais les bits 4, 5, 13 à 15.
    assert!(total.flags.keys().all(|f| f & 0xFFF0 == 0x1FC0));
    // Un morceau dessiné avec un matériau éclairé a toujours des normales.
    assert!(total.draws.keys().all(|&(lit, normals, _)| !lit || normals));
}
