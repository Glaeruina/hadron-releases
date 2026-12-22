//! `hadron-rom` : lecture d'une ROM Nintendo DS.
//!
//! Déjà disponible : l'en-tête, la FAT, la FNT (noms et arborescence) et les tables
//! des overlays, la décompression LZ10 et les archives NARC (Phase 1 de `docs/PLAN.md`).

mod bytes;
mod fat;
mod fnt;
mod header;
mod lz;
mod narc;
mod overlay;
mod rom;

pub use fat::{FAT_ENTRY_SIZE, FatEntry};
pub use fnt::{DIR_ID_BASE, FntError, NamedFile};
pub use header::{CpuBinary, HEADER_SIZE, Header, HeaderError, Region};
pub use lz::{DecompressError, LZ10_MAGIC, decompress_lz10, decompress_lz10_strict};
pub use narc::{NARC_MAGIC, Narc, NarcError};
pub use overlay::{OVERLAY_ENTRY_SIZE, Overlay};
pub use rom::{Rom, RomError, RomFile};
