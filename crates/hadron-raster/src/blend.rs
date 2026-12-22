//! Le mélange d'une rangée de pixels, pour la feuille des HUD du client (`hadron_client::hud_wide`).
//!
//! Ici, et pas dans le client, parce que cette crate est toujours compilée optimisée : la boucle
//! touche plusieurs millions de pixels par seconde, aussi en debug.

/// Une couleur : rouge, vert, bleu, opacité (0 à 1). Les pixels de la feuille sont prémultipliés,
/// la couleur posée ne l'est pas.
pub type Color = [f32; 4];

/// Pose `color` sur toute la rangée, par-dessus.
pub fn blend_span(pixels: &mut [Color], color: Color) {
    let a = color[3];
    if a <= 0.0 {
        return;
    }
    let add = [color[0] * a, color[1] * a, color[2] * a, a];
    let keep = 1.0 - a;
    for d in pixels {
        for (d, add) in d.iter_mut().zip(add) {
            *d = add + *d * keep;
        }
    }
}

/// Pose `color` sur la rangée, chaque pixel couvert de sa part `covers` (bornée à 1).
pub fn blend_covers(pixels: &mut [Color], color: Color, covers: &[f32]) {
    for (d, cover) in pixels.iter_mut().zip(covers) {
        let a = color[3] * cover.min(1.0);
        if a > 0.0 {
            for i in 0..3 {
                d[i] = color[i] * a + d[i] * (1.0 - a);
            }
            d[3] = a + d[3] * (1.0 - a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une rangée pleine et des pixels couverts donnent la même chose que le mélange écrit à la
    /// main ; une part nulle ne touche pas le pixel.
    #[test]
    fn a_span_blends_like_one_pixel() {
        let under = [0.1, 0.2, 0.3, 0.5];
        let color = [1.0, 0.5, 0.0, 0.25];
        let want = [0.325, 0.275, 0.225, 0.625];
        let close = |a: Color| a.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-6);
        let mut span = [under; 3];
        blend_span(&mut span, color);
        assert!(span.into_iter().all(close), "{span:?}");
        let mut covered = [under; 3];
        blend_covers(&mut covered, color, &[1.0, 0.0, 2.0]);
        assert!(close(covered[0]) && close(covered[2]), "{covered:?}");
        assert_eq!(covered[1], under);
    }
}
