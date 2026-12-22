//! La réserve des numéros de polygone du Garage (`PolyIdPoolAssignModel`, EXP-067 G7).
//!
//! Image : un vestiaire de 62 casiers numérotés. Chaque modèle qui se monte (le décor, puis le
//! corps, le gun, la bombe, le pod, les jambes) range chacun de ses matériaux dans le plus petit
//! casier libre ; un modèle démonté rend ses casiers. Au fil des listes (le décor remplacé par
//! `DIO_PARTS`, des pièces rechargées), les numéros se mélangent ; l'anticrénelage des bords en
//! dépend (deux polygones de numéros différents ont un bord entre eux).
//!
//! `[CRA][code lu ; CONFIRMÉ EXP-067 G7 : relevés de la puce]` : le plus petit numéro libre, de 1
//! à 62, à chaque matériau, dans l'ordre des chargements.

/// Un modèle monté : son nom (le fichier de sa fiche) et les numéros de ses matériaux.
type Mounted = Option<(String, Vec<u32>)>;

/// Les numéros d'un dessin : ceux du décor, puis ceux du corps, du gun, de la bombe, du pod et
/// des jambes.
pub type PolyIds = (Vec<u32>, [Vec<u32>; 5]);

/// La réserve et ce qui y est monté.
#[derive(Clone, Debug, Default)]
pub struct PolyIdPool {
    used: u64,
    floor: Mounted,
    parts: [Mounted; 5],
}

impl PolyIdPool {
    fn take(&mut self, count: usize) -> Vec<u32> {
        (0..count)
            .map(|_| {
                // (Une réserve pleine rend 62 ; le jeu laisserait au matériau son numéro.
                // Sans effet : 36 casiers au plus sur 62, test
                // `content::the_garage_never_fills_the_polygon_numbers`.)
                let id = (1..63).find(|&i| self.used & (1 << i) == 0).unwrap_or(62);
                self.used |= 1 << id;
                id
            })
            .collect()
    }

    fn mount(&mut self, slot: &mut Mounted, (name, count): (&str, usize)) {
        if slot
            .as_ref()
            .is_some_and(|(n, ids)| n == name && ids.len() == count)
        {
            return;
        }
        if let Some((_, ids)) = slot.take() {
            for id in ids {
                self.used &= !(1 << id);
            }
        }
        *slot = Some((name.to_owned(), self.take(count)));
    }

    /// Le décor `floor` monté (nom, nombre de matériaux), s'il change.
    pub fn mount_floor(&mut self, floor: (&str, usize)) {
        let mut slot = self.floor.take();
        self.mount(&mut slot, floor);
        self.floor = slot;
    }

    /// Le décor puis les cinq pièces montés, chacun s'il change (démonté, puis remonté sur les
    /// plus petits numéros libres) ; rend les numéros de chacun.
    pub fn sync(&mut self, floor: (&str, usize), parts: [(&str, usize); 5]) -> PolyIds {
        self.mount_floor(floor);
        for (k, part) in parts.into_iter().enumerate() {
            let mut slot = self.parts[k].take();
            self.mount(&mut slot, part);
            self.parts[k] = slot;
        }
        let ids = |m: &Mounted| m.as_ref().map(|(_, ids)| ids.clone()).unwrap_or_default();
        (
            ids(&self.floor),
            std::array::from_fn(|k| ids(&self.parts[k])),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freed_numbers_are_reused_smallest_first() {
        let mut pool = PolyIdPool::default();
        let parts = [("A", 2), ("B", 1), ("C", 1), ("D", 1), ("E", 1)];
        let (floor, robo) = pool.sync(("DIO", 3), parts);
        assert_eq!(floor, [1, 2, 3]);
        assert_eq!(robo[0], [4, 5]);
        // Un décor de 2 matériaux à la place de celui de 3 : 1 et 2 ; le 3 reste libre.
        let (floor, _) = pool.sync(("PARTS", 2), parts);
        assert_eq!(floor, [1, 2]);
        // Une pièce rechargée prend le 3, puis la suite après le Robo.
        let mut changed = parts;
        changed[1] = ("B2", 2);
        let (_, robo) = pool.sync(("PARTS", 2), changed);
        assert_eq!(robo[1], [3, 6]);
        // Le décor de 3 matériaux remonté : 1, 2, puis le premier libre après le Robo.
        let (floor, _) = pool.sync(("DIO", 3), changed);
        assert_eq!(floor, [1, 2, 10]);
    }
}
