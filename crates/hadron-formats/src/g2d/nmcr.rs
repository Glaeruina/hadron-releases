//! NMCR : les **multicellules** (« plusieurs cellules animées, posées ensemble »).
//!
//! Image simple : une cellule (NCER) est une vignette ; une animation de cellules (NANR) fait
//! défiler des vignettes ; une **multicellule** est un petit théâtre où l'on place plusieurs
//! de ces animations côte à côte, chacune à sa place. Le grand portrait de Notes en est un :
//! le corps d'un côté, la tête de l'autre, chacun avec son animation (la bouche qui bouge…).
//!
//! Bloc `MCBK` : une table des multicellules, puis une table des **nœuds** (un nœud = « telle
//! séquence du NANR, à telle place »). Quelle multicellule montrer, et combien de temps, est
//! dit par un NMAR : même forme qu'un NANR (voir `read_multi_cell_animation_bank`).
//! Description complète et statuts : `docs/re/formats/nitro-2d.md`.

use binrw::binread;

use super::Container;
use crate::FormatError;
use crate::nitro::read_at;

/// La partie fixe du bloc `MCBK` (après ses 8 octets d'en-tête, 20 octets) [DS][COMMUNAUTÉ
/// NitroPaint] ; valeurs relevées sur les 238 NMCR de CRA [CRA][CONFIRMÉ EXP-067].
#[binread]
#[br(little)]
struct McbkHead {
    /// Nombre de multicellules (4, une fois 1, dans CRA).
    multi_cell_count: u16,
    /// Bourrage : toujours `0xBEEF` dans CRA.
    #[br(temp)]
    _padding: u16,
    /// Début de la table des multicellules, compté depuis le contenu du bloc (20 dans CRA).
    multi_cell_offset: u32,
    /// Début de la table des nœuds, compté depuis le contenu du bloc.
    node_offset: u32,
    // Suivent deux mots toujours nuls dans CRA (une place pour un pointeur posé à
    // l'exécution [HYPOTHÈSE, hors d'atteinte : mots toujours nuls dans les fichiers], puis un mot inutilisé) : on ne les lit pas.
}

/// Une entrée de la table des multicellules (8 octets) [DS][COMMUNAUTÉ NitroPaint] ; le jeu la
/// lit ainsi (`NNS_G2dGetMultiCellDataByIdx`, `MultiCellBankMaxCellAnims`) [CRA][CONFIRMÉ EXP-067].
#[binread]
#[br(little)]
struct MultiCellEntry {
    node_count: u16,
    cell_animation_count: u16,
    /// Premier nœud, compté depuis le début de la table des nœuds (en octets).
    first_node: u32,
}

/// Un nœud tel qu'écrit (8 octets) [DS][COMMUNAUTÉ NitroPaint, `CELL_HIERARCHY`].
#[binread]
#[br(little)]
struct NodeEntry {
    sequence: u16,
    x: i16,
    y: i16,
    attributes: u16,
}

/// Un nœud : « jouer la séquence `sequence` du NANR, à la place (`x`, `y`) ».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MultiCellNode {
    /// N° de séquence dans le NANR de la même archive [CRA][CONFIRMÉ EXP-067 : tous existent].
    pub sequence: u16,
    /// Place du nœud, en pixels, par rapport à l'origine de la multicellule (le jeu l'ajoute
    /// au décalage de la cellule : `MultiCellNodeToOams`).
    pub x: i16,
    pub y: i16,
    /// Le mot d'attributs brut ; ses morceaux par `play_mode` et `cell_animation`.
    /// Dans CRA, l'octet faible vaut toujours `0x21` [CRA][CONFIRMÉ EXP-067] : mode 1, plus le
    /// bit 5, dont le code du jeu lu ne se sert pas [INCONNU].
    pub attributes: u16,
}

impl MultiCellNode {
    /// Bits 0–3 : comment la séquence du nœud démarre. À 1, le jeu l'avance d'emblée au temps
    /// donné à la multicellule (modulo sa durée si elle boucle) ; sinon elle part du début
    /// [CRA][CONFIRMÉ EXP-067, lecture de `MultiCellInstanceSetData`]. Toujours 1 dans CRA.
    pub fn play_mode(&self) -> u8 {
        // `& 0xF` garde les 4 bits du bas ; `as u8` est sans perte (valeur < 16).
        (self.attributes & 0xF) as u8
    }

    /// Bits 8–15 : n° de l'animation de cellules du nœud, de 0 à `cell_animation_count - 1`.
    /// Des nœuds de même n° partagent une seule animation (le jeu, dans ce cas, range une
    /// animation par n° et non par nœud) [CRA][CONFIRMÉ EXP-067, lecture de
    /// `MultiCellInstanceSetData` et `NNS_G2dMakeSimpleMultiCellToOams`]. Dans CRA, chaque
    /// nœud a le sien (0, 1, 2…).
    pub fn cell_animation(&self) -> u8 {
        // `>> 8` descend l'octet fort à la place de l'octet faible.
        (self.attributes >> 8) as u8
    }
}

/// Une multicellule : ses nœuds, dans l'ordre du fichier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiCell {
    /// Nombre d'animations de cellules distinctes (le plus grand `cell_animation` + 1).
    pub cell_animation_count: u16,
    pub nodes: Vec<MultiCellNode>,
}

/// Un fichier NMCR décodé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiCellBank {
    pub version: u16,
    pub multi_cells: Vec<MultiCell>,
    /// Signatures des blocs, à l'endroit (`MCBK` seul dans CRA).
    pub blocks: Vec<String>,
}

/// Lit un fichier NMCR (déjà décompressé).
pub fn read_multi_cell_bank(bytes: &[u8]) -> Result<MultiCellBank, FormatError> {
    // L'enveloppe commune des fichiers 2D, puis le seul bloc utile.
    let container = Container::read(bytes, b"NMCR")?;
    let block = container.require(b"MCBK", "MCBK")?;
    let head: McbkHead = read_at(block, 0)?;
    // Les deux tables : adresses comptées depuis le début du contenu du bloc.
    let (table, nodes_at) = (head.multi_cell_offset as usize, head.node_offset as usize);

    let mut multi_cells = Vec::with_capacity(usize::from(head.multi_cell_count));
    for i in 0..usize::from(head.multi_cell_count) {
        // L'entrée n° i : 8 octets chacune, à la suite.
        let entry: MultiCellEntry = read_at(block, table + 8 * i)?;
        // Ses nœuds : 8 octets chacun, à partir de `first_node` dans la table des nœuds.
        let first = nodes_at + entry.first_node as usize;
        let nodes = (0..usize::from(entry.node_count))
            .map(|k| {
                // `?` dans la fermeture : la première erreur arrête tout (`collect` en `Result`).
                let node: NodeEntry = read_at(block, first + 8 * k)?;
                Ok(MultiCellNode {
                    sequence: node.sequence,
                    x: node.x,
                    y: node.y,
                    attributes: node.attributes,
                })
            })
            .collect::<Result<Vec<_>, FormatError>>()?;
        multi_cells.push(MultiCell {
            cell_animation_count: entry.cell_animation_count,
            nodes,
        });
    }

    Ok(MultiCellBank {
        version: container.version,
        multi_cells,
        blocks: container.names(),
    })
}

#[cfg(test)]
mod tests {
    use super::super::{build_file, le};
    use super::*;

    #[test]
    fn reads_two_multi_cells_and_their_nodes() {
        // En-tête : 2 multicellules, bourrage, table à 20, nœuds à 36, deux mots nuls.
        let mut block = le(&[(2, 2), (0xBEEF, 2), (20, 4), (36, 4), (0, 4), (0, 4)]);
        // Multicellules : 1 nœud (le n° 0), puis 2 nœuds (à partir de l'octet 8 des nœuds).
        block.extend(le(&[(1, 2), (1, 2), (0, 4), (2, 2), (2, 2), (8, 4)]));
        // Nœuds : séquence 3 en (0, 0) ; séquence 1 en (-32, 0) ; séquence 0 en (16, -8).
        block.extend(le(&[(3, 2), (0, 2), (0, 2), (0x0021, 2)]));
        block.extend(le(&[
            (1, 2),
            ((-32i16) as u16 as u32, 2),
            (0, 2),
            (0x0021, 2),
        ]));
        block.extend(le(&[
            (0, 2),
            (16, 2),
            ((-8i16) as u16 as u32, 2),
            (0x0121, 2),
        ]));
        let bank = read_multi_cell_bank(&build_file(b"NMCR", &[(b"MCBK", block)])).unwrap();

        assert_eq!(bank.blocks, ["MCBK"]);
        assert_eq!(bank.multi_cells.len(), 2);
        assert_eq!(bank.multi_cells[0].nodes[0].sequence, 3);
        let second = &bank.multi_cells[1];
        assert_eq!(second.cell_animation_count, 2);
        let places: Vec<_> = second
            .nodes
            .iter()
            .map(|n| (n.sequence, n.x, n.y))
            .collect();
        assert_eq!(places, [(1, -32, 0), (0, 16, -8)]);
        // Le mot d'attributs découpé : mode 1, animation n° 0 puis 1.
        let node = second.nodes[1];
        assert_eq!((node.play_mode(), node.cell_animation()), (1, 1));
        assert_eq!(second.nodes[0].cell_animation(), 0);
    }

    #[test]
    fn rejects_a_node_table_too_short() {
        // Une multicellule de 2 nœuds, mais un seul nœud écrit.
        let mut block = le(&[(1, 2), (0xBEEF, 2), (20, 4), (28, 4), (0, 4), (0, 4)]);
        block.extend(le(&[(2, 2), (2, 2), (0, 4)]));
        block.extend(le(&[(0, 2), (0, 2), (0, 2), (0x0021, 2)]));
        let file = build_file(b"NMCR", &[(b"MCBK", block)]);
        assert!(read_multi_cell_bank(&file).is_err());
    }
}
