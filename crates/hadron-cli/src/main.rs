//! Point d'entrée de l'outil en ligne de commande `hadron`.
//!
//! Sous-commandes (exemple : `cargo run -p hadron-cli -- ls rom/cra-usa.nds`) :
//! - `hadron info <rom>` : en-tête et résumés de la FAT, de la FNT et des overlays ;
//! - `hadron ls <rom> [archive]` : les fichiers de la ROM, ou ceux d'une archive NARC ;
//! - `hadron overlays <rom>` : les tables des overlays ;
//! - `hadron extract <rom> <dossier>` : toute la ROM, rangée comme le fait `ndstool -x` ;
//! - `hadron formats <rom>` : inventaire des formats (signatures), enveloppes ouvertes ;
//! - `hadron dump <rom> <chemin>` : fiches `perform` (un fichier ou un dossier) en JSON ;
//! - `hadron textures <rom> <chemin> [--png <dossier>]` : textures d'un modèle NSBMD,
//!   écrites en PNG sur demande ;
//! - `hadron model <rom> <chemin>` : en-tête et squelette des modèles d'un fichier NSBMD ;
//! - `hadron gltf <rom> <chemin> <sortie.glb>` : un modèle en glTF, avec ses textures ;
//! - `hadron animation <rom> <chemin>` : les pistes d'une animation NSBCA ;
//! - `hadron bodies <rom>` : inventaire des corps (modèle, échelle, squelette, animations) ;
//! - `hadron parts <rom>` : inventaire des pièces et de leurs os d'accroche ;
//! - `hadron guns <rom>` : inventaire des pistolets (chemins du tir jamais vérifiés, familles) ;
//! - `hadron charges <rom> [--redux <rom>]` : inventaire des attaques chargées (bloc
//!   `body + 0x270`, animation de la case 32, changements de Redux) ;
//! - `hadron stages <rom>` : inventaire des arènes (noms des fiches, collisions, repères) ;
//! - `hadron bg2d <rom> <chemin> [--png <dossier>]` : fichiers 2D (NCLR, NCGR, NSCR, NCER,
//!   NANR) d'une archive ou un seul, décrits et exportés en PNG ;
//! - `hadron save <sauvegarde>` : les blocs de la sauvegarde (64 Kio) et ce qu'on en lit.

mod animation;
mod bg2d;
mod bodies;
mod charges;
mod dump;
mod extract;
mod gltf;
mod guns;
mod map_edges;
mod model;
mod music;
mod parts;
mod scripts;
mod stages;
mod survey;
mod textures;

use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use anyhow::Context;
use clap::{Parser, Subcommand};
// Les octets en clair d'un fichier (LZ10, archive NARC) : les sous-commandes l'appellent
// `crate::plain_file`.
use hadron_assets::plain_file;
use hadron_rom::{
    CpuBinary, Header, NARC_MAGIC, Narc, Overlay, Region, Rom, RomFile, decompress_lz10,
};

/// Outil d'exploration de la ROM de Custom Robo Arena.
#[derive(Parser)]
#[command(name = "hadron", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

/// Les sous-commandes. Chaque commentaire `///` devient le texte de `hadron --help`.
#[derive(Subcommand)]
enum Command {
    /// Affiche l'en-tête et un résumé de la FAT, de la FNT et des overlays.
    Info { rom: PathBuf },
    /// Liste les fichiers de la ROM (ID, taille, chemin), ou ceux d'une archive NARC.
    Ls {
        rom: PathBuf,
        /// Chemin d'une archive dans la ROM ; décompressée d'abord si elle est en LZ10.
        archive: Option<String>,
    },
    /// Affiche les tables des overlays ARM9 et ARM7.
    Overlays { rom: PathBuf },
    /// Extrait toute la ROM dans un dossier, rangée comme le fait `ndstool -x`.
    Extract { rom: PathBuf, out: PathBuf },
    /// Inventaire des formats : signature, nombre, enveloppes (LZ10, NARC), dossiers.
    Formats { rom: PathBuf },
    /// Affiche des fiches `perform` en JSON : un fichier, ou tout un dossier.
    Dump {
        rom: PathBuf,
        /// Chemin dans la ROM : `perform/gun/gun001.bin` ou `perform/gun`.
        path: String,
    },
    /// Liste les textures et les palettes d'un modèle NSBMD (compressé en LZ10 ou non).
    Textures {
        rom: PathBuf,
        /// Chemin dans la ROM : `model_hi/body_parts/SV_01_H.nsbmdlz`.
        path: String,
        /// Écrit aussi chaque texture en PNG dans ce dossier (`<nom>.png`).
        #[arg(long)]
        png: Option<PathBuf>,
    },
    /// Affiche les pistes d'une animation NSBCA, os par os.
    Animation {
        rom: PathBuf,
        /// Chemin dans la ROM : `model_lo/body_motion/NRM_RUN_BB.nsbcalz`.
        path: String,
    },
    /// Écrit un modèle NSBMD en glTF binaire (`.glb`), avec ses textures, pour Blender.
    Gltf {
        rom: PathBuf,
        /// Chemin dans la ROM, éventuellement dans une archive : `diorama/DIO00_4.lz/dio.nsbmd`.
        path: String,
        /// Fichier `.glb` à écrire.
        out: PathBuf,
        /// Animation(s) NSBCA à joindre (option répétable) :
        /// `--anim model_lo/body_motion/NRM_RUN_BB.nsbcalz`.
        #[arg(long = "anim")]
        animations: Vec<String>,
    },
    /// Affiche l'en-tête et le squelette (os) des modèles d'un fichier NSBMD.
    Model {
        rom: PathBuf,
        /// Chemin dans la ROM : `model_hi/body_parts/SV_01_H.nsbmdlz`.
        path: String,
    },
    /// Inventaire des 62 corps : modèle, échelle, squelette, table d'animations.
    Bodies { rom: PathBuf },
    /// Inventaire des pièces (pistolets, bombes, pods, jambes) : os d'accroche (H-035).
    Parts { rom: PathBuf },
    /// Inventaire des pistolets : chemins du tir jamais vérifiés, familles, copies.
    Guns { rom: PathBuf },
    /// Inventaire des attaques chargées : bloc `body + 0x270..0x2A3`, animation `ATK_…`.
    Charges {
        rom: PathBuf,
        /// ROM patchée par Redux : affiche les champs qu'elle change.
        #[arg(long)]
        redux: Option<PathBuf>,
    },
    /// Inventaire des arènes : noms lus dans les fiches `perform/stage`, collisions, repères.
    Stages { rom: PathBuf },
    /// Les maquettes des côtés de carte prolongés au 16:9 (13.6) : PNG et `index.html` dans `out`.
    MapEdges { rom: PathBuf, out: PathBuf },
    /// Sans numéro : les morceaux de l'archive son. Avec : le morceau rendu dans un WAV
    /// (maquettes sonores de la Phase 13).
    Music {
        rom: PathBuf,
        /// Numéro du morceau (`hadron music <rom>` les liste).
        seq: Option<i32>,
        #[arg(long)]
        wav: Option<PathBuf>,
        /// Durée rendue, en secondes.
        #[arg(long, default_value_t = 60)]
        seconds: u32,
        /// Interpolation des échantillons : off (la DS), linear, cubic, sinc.
        #[arg(long, default_value = "off")]
        smoothing: String,
        /// Sortie gardée sur 16 bits (la DS la réduit à 10 bits).
        #[arg(long)]
        full_depth: bool,
    },
    /// Liste les fiches des familles demandées, une ligne `famille;fiche`, sans les fiches
    /// d'outil `998` et `999` : la liste du balayage d'EXP-037
    /// (`hadron sheets rom/cra-usa.nds body gun bomb pod leg > traces/bizhawk/sweep.txt`).
    Sheets {
        rom: PathBuf,
        /// Familles de `perform/` : `body`, `gun`, `bomb`, `pod`, `leg`…
        #[arg(required = true)]
        families: Vec<String>,
    },
    /// Décrit les fichiers 2D (NCLR, NCGR, NSCR, NCER, NANR) d'une archive, ou un seul
    /// fichier, et les exporte en PNG : fonds, cellules, planches de tuiles.
    Bg2d {
        rom: PathBuf,
        /// Archive ou fichier dans la ROM : `stage/BG_stage018.lz`, `battle/2d_up.lz`.
        path: String,
        /// Écrit les images dans ce dossier.
        #[arg(long)]
        png: Option<PathBuf>,
        /// Impose les tuiles (nom dans l'archive ou chemin dans la ROM) au lieu de
        /// l'assortiment par les noms.
        #[arg(long)]
        char: Option<String>,
        /// Impose la palette (nom dans l'archive ou chemin dans la ROM).
        #[arg(long)]
        plt: Option<String>,
    },
    /// Les scripts de l'aventure (`NSF0`, EXP-071) : sans `--map`, le comptage des commandes
    /// sur tous les scripts ; avec, le désassemblage du script de cette carte ce jour-là.
    Scripts {
        rom: PathBuf,
        /// Le jour de l'histoire (`script2/day/dayNNN`).
        #[arg(long, default_value_t = 0)]
        day: u32,
        /// La carte (nom de scène : `all_map000`) ; aussi `director`, `debug`, `default`.
        #[arg(long)]
        map: Option<String>,
        /// Le recensement de l'histoire, jour par jour (12.4 a).
        #[arg(long)]
        days: bool,
        /// Le recensement des événements du jour `--day` (l'après-jeu, AJ2) : chaque groupe
        /// `event/…` de chaque carte, son code et ses répliques.
        #[arg(long)]
        events: bool,
    },
    /// La table des cartes de l'aventure (EXP-072) ; avec `--save`, les commandes jouées au
    /// chargement de chaque carte, au jour de la partie.
    Maps {
        rom: PathBuf,
        #[arg(long)]
        save: Option<PathBuf>,
        /// La grille des murs d'une carte (nom de fichier : `player_house`), en caractères.
        #[arg(long)]
        grid: Option<String>,
    },
    /// Lit une sauvegarde (64 Kio, `rom/cra-usa.sav`) comme au démarrage du jeu : l'état de
    /// chaque bloc, puis ce qu'on en sait lire.
    Save { save: PathBuf },
}

fn main() -> anyhow::Result<()> {
    // `parse` lit les arguments ; en cas d'erreur, clap affiche l'aide et quitte (code 2).
    let cli = Cli::parse();

    match cli.command {
        Command::Info { rom } => {
            let rom = open(&rom)?;
            print_header(rom.header());
            println!();
            print_fat_summary(&rom);
            println!();
            print_fnt_summary(&rom);
            println!();
            print_overlays("Overlays ARM9", rom.arm9_overlays());
            print_overlays("Overlays ARM7", rom.arm7_overlays());
        }
        Command::Ls { rom, archive } => list(&open(&rom)?, archive.as_deref())?,
        Command::Overlays { rom } => {
            let rom = open(&rom)?;
            print_overlays("Overlays ARM9", rom.arm9_overlays());
            print_overlays("Overlays ARM7", rom.arm7_overlays());
        }
        Command::Extract { rom, out } => {
            let count = extract::extract_all(&open(&rom)?, &out)?;
            println!("{count} fichiers écrits dans {}", out.display());
        }
        Command::Formats { rom } => survey::run(&open(&rom)?),
        Command::Dump { rom, path } => dump::run(&open(&rom)?, &path)?,
        Command::Model { rom, path } => model::run(&open(&rom)?, &path)?,
        Command::Animation { rom, path } => animation::run(&open(&rom)?, &path)?,
        Command::Gltf {
            rom,
            path,
            out,
            animations,
        } => gltf::run(&open(&rom)?, &path, &out, &animations)?,
        Command::Textures { rom, path, png } => textures::run(&open(&rom)?, &path, png.as_deref())?,
        Command::Bodies { rom } => bodies::run(&open(&rom)?)?,
        Command::Parts { rom } => parts::run(&open(&rom)?)?,
        Command::Guns { rom } => guns::run(&open(&rom)?)?,
        Command::Charges { rom, redux } => charges::run(&open(&rom)?, redux.as_deref())?,
        Command::Stages { rom } => stages::run(&open(&rom)?)?,
        Command::MapEdges { rom, out } => map_edges::run(&open(&rom)?, &out)?,
        Command::Music {
            rom,
            seq,
            wav,
            seconds,
            smoothing,
            full_depth,
        } => {
            use hadron_audio::chip::Smoothing;
            let smoothing = match smoothing.as_str() {
                "off" => Smoothing::Off,
                "linear" => Smoothing::Linear,
                "cubic" => Smoothing::Cubic,
                "sinc" => Smoothing::Sinc,
                other => {
                    anyhow::bail!("interpolation inconnue : {other} (off, linear, cubic, sinc)")
                }
            };
            music::run(
                &open(&rom)?,
                seq,
                wav.as_deref(),
                seconds,
                smoothing,
                full_depth,
            )?;
        }
        Command::Sheets { rom, families } => {
            let rom = open(&rom)?;
            for family in &families {
                for sheet in hadron_assets::sheet_names(&rom, family) {
                    // `gun998` (pose), `gun999` (factice) : des fiches d'outil, pas des pièces.
                    if !sheet.ends_with("998") && !sheet.ends_with("999") {
                        println!("{family};{sheet}");
                    }
                }
            }
        }
        Command::Bg2d {
            rom,
            path,
            png,
            char,
            plt,
        } => bg2d::run(
            &open(&rom)?,
            &path,
            png.as_deref(),
            &bg2d::Overrides {
                char: char.as_deref(),
                plt: plt.as_deref(),
            },
        )?,
        Command::Scripts {
            rom,
            day,
            map,
            days,
            events,
        } => scripts::run(&open(&rom)?, day, map.as_deref(), days, events)?,
        Command::Maps {
            rom,
            grid: Some(name),
            ..
        } => scripts::grid(&open(&rom)?, &name)?,
        Command::Maps { rom, save, .. } => scripts::maps(&open(&rom)?, save.as_deref())?,
        Command::Save { save } => print_save(&save)?,
    }
    Ok(())
}

/// `hadron save` : l'état des quatre blocs, puis les champs déjà découpés.
fn print_save(path: &Path) -> anyhow::Result<()> {
    use hadron_formats::{BlockKind, BlockRead, read_block, read_save};
    let bytes =
        std::fs::read(path).with_context(|| format!("impossible de lire {}", path.display()))?;
    let save = read_save(&bytes)?;
    for kind in [
        BlockKind::System,
        BlockKind::Game,
        BlockKind::E600,
        BlockKind::Bc00,
    ] {
        let [a, b] = kind.copies();
        let state = match read_block(&bytes, kind) {
            // Laquelle des deux copies : comparer les adresses dans le fichier.
            BlockRead::Valid(block) if block.as_ptr() == bytes[a..].as_ptr() => "1re copie",
            BlockRead::Valid(_) => "2e copie (la 1re est abîmée)",
            BlockRead::Missing => "absent",
            BlockRead::Corrupt => "ABÎMÉ",
        };
        println!(
            "{kind:?} : 0x{:X} octets en 0x{a:X} et 0x{b:X} : {state}",
            kind.size()
        );
    }
    if save.broken {
        println!("Sauvegarde abîmée : le jeu remettrait tout à neuf.");
    }
    if let Some(system) = &save.system {
        println!(
            "Joueur : {:?}, touches {}, main au Garage {}, caméra {}",
            system.player_name(),
            system.key_config,
            system.garage_hand,
            system.camera_option
        );
    }
    if let Some(game) = &save.game {
        println!(
            "Partie : état {}, argent {}, expérience {}, temps de jeu {} tics",
            game.state, game.money, game.exp, game.play_time
        );
    }
    Ok(())
}

/// Lit le fichier et l'ouvre comme une ROM, avec un message clair en cas d'échec.
fn open(path: &Path) -> anyhow::Result<Rom> {
    let bytes =
        std::fs::read(path).with_context(|| format!("impossible de lire {}", path.display()))?;
    Rom::from_bytes(bytes)
        .with_context(|| format!("{} n'est pas une ROM DS lisible", path.display()))
}

/// `hadron ls` : une ligne par fichier, de la ROM ou de l'archive `archive`.
fn list(rom: &Rom, archive: Option<&str>) -> anyhow::Result<()> {
    let Some(path) = archive else {
        return print_file_lines(rom.files());
    };

    let file = rom
        .file(path)
        .with_context(|| format!("{path} : fichier absent de la ROM"))?;
    // Une archive en clair est copiée (le `Narc` doit posséder ses octets) ;
    // sinon, on tente la décompression LZ10, qui produit déjà des octets à nous.
    let bytes = if file.data.starts_with(NARC_MAGIC) {
        file.data.to_vec()
    } else {
        decompress_lz10(file.data).with_context(|| format!("{path} : ni NARC, ni LZ10"))?
    };
    let narc =
        Narc::from_bytes(bytes).with_context(|| format!("{path} n'est pas une archive NARC"))?;
    print_file_lines(narc.files())
}

/// Une ligne `   ID    taille  chemin` par fichier.
///
/// `println!` panique si la sortie est fermée (par exemple `hadron ls … | head`) ;
/// `writeln!` rend une erreur à la place. Un tuyau fermé n'est pas un échec : le
/// lecteur a eu ce qu'il voulait, on s'arrête simplement.
fn print_file_lines<'a>(files: impl Iterator<Item = RomFile<'a>>) -> anyhow::Result<()> {
    let mut out = std::io::stdout().lock();
    for file in files {
        match writeln!(out, "{:>5} {:>9}  {}", file.id, file.data.len(), file.path) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::BrokenPipe => return Ok(()),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

/// Une ligne par overlay : zone occupée en RAM, taille, BSS, fichier, compression.
fn print_overlays(name: &str, overlays: &[Overlay]) {
    println!("{name:<18}: {} overlays", overlays.len());
    for o in overlays {
        println!(
            "  overlay {:>4}    : RAM 0x{:08X} → 0x{:08X} ({} octets + BSS {}), fichier {}, {}",
            o.id,
            o.ram_address,
            o.ram_end(),
            o.ram_size,
            o.bss_size,
            o.file_id,
            if o.is_compressed() {
                "compressé"
            } else {
                "non compressé"
            }
        );
    }
}

/// Nombre de fichiers nommés et les premiers chemins de l'arborescence.
fn print_fnt_summary(rom: &Rom) {
    let named = rom.files().count();
    println!(
        "FNT               : {named} fichiers nommés ({} sans nom : les overlays)",
        rom.file_count() - named
    );
    for file in rom.files().take(8) {
        println!(
            "  fichier {:>4}    : {} ({} octets)",
            file.id,
            file.path,
            file.data.len()
        );
    }
    println!("  …");
}

/// Nombre de fichiers, taille totale, et les premières entrées de la FAT.
fn print_fat_summary(rom: &Rom) {
    let fat = rom.fat();
    let total: u64 = fat.iter().map(|entry| u64::from(entry.len())).sum();
    let empty = fat.iter().filter(|entry| entry.is_empty()).count();
    println!(
        "FAT               : {} fichiers, {total} octets au total, {empty} vides",
        rom.file_count()
    );
    for (id, entry) in fat.iter().enumerate().take(8) {
        println!(
            "  fichier {id:>4}    : 0x{:07X} → 0x{:07X} ({} octets)",
            entry.start,
            entry.end,
            entry.len()
        );
    }
    println!("  …");
}

/// Affiche l'en-tête sous forme de liste lisible.
fn print_header(h: &Header) {
    println!("Titre             : {}", h.title);
    println!("Code de jeu       : {}", h.game_code);
    println!("Code éditeur      : {}", h.maker_code);
    println!("Code d'unité      : {}", h.unit_code);
    println!(
        "Capacité          : {} (soit {} octets)",
        h.device_capacity,
        h.capacity_bytes()
    );
    println!("Version           : {}", h.rom_version);
    print_cpu("ARM9", &h.arm9);
    print_cpu("ARM7", &h.arm7);
    print_region("FNT", &h.fnt);
    print_region("FAT", &h.fat);
    print_region("Overlays ARM9", &h.arm9_overlays);
    print_region("Overlays ARM7", &h.arm7_overlays);
    println!("Bannière          : 0x{:X}", h.banner_offset);
    println!("Taille utilisée   : 0x{:X} octets", h.used_rom_size);
    println!("CRC16 de l'en-tête: 0x{:04X}", h.header_crc16);
}

fn print_cpu(name: &str, cpu: &CpuBinary) {
    println!(
        "{name:<18}: ROM 0x{:X}, entrée 0x{:08X}, RAM 0x{:08X}, taille 0x{:X}",
        cpu.rom_offset, cpu.entry_address, cpu.ram_address, cpu.size
    );
}

fn print_region(name: &str, region: &Region) {
    println!(
        "{name:<18}: offset 0x{:X}, taille 0x{:X}",
        region.offset, region.size
    );
}
