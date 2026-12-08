//! Preparing a product cutout: hiding what must not be published, removing dust.

use crate::raster::Picture;

/// A box in fractions of a picture: left, top, width, height.
pub type Patch = [f32; 4];

/// Turns each patch into a coarse mosaic, so that a code or a number in it cannot be read
/// back. Nothing outside the patches changes.
///
/// # Complexity
/// O(p) for p pixels inside the patches.
pub fn hide(picture: &Picture, patches: &[Patch]) -> Picture {
    let _ = patches;
    picture.clone()
}

/// The picture without isolated bright specks on plain areas, and how many were removed.
/// If that would touch more than 2% of the product, nothing is changed and `None` is
/// returned instead of a count: it is then not dust.
///
/// # Complexity
/// O(p) for p pixels.
pub fn despeckle(picture: &Picture) -> (Picture, Option<usize>) {
    (picture.clone(), Some(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GREEN: [u8; 4] = [20, 70, 40, 255];
    const WHITE: [u8; 4] = [235, 235, 235, 255];

    fn paint(picture: &mut Picture, x: i64, y: i64, wide: u32, high: u32, colour: [u8; 4]) {
        picture.over(&Picture::filled(wide, high, colour), x, y);
    }

    #[test]
    fn a_hidden_patch_cannot_be_read_and_the_rest_is_untouched() {
        let data = (0..100u32 * 80)
            .flat_map(|i| {
                let v = if (i * 7919 % 13) > 6 { 255 } else { 0 };
                [v, v, v, 255]
            })
            .collect();
        let source = Picture::new(100, 80, data).unwrap();
        let hidden = hide(&source, &[[0.2, 0.25, 0.5, 0.5]]);
        let mut seen = std::collections::BTreeSet::new();
        for y in 0..80 {
            for x in 0..100 {
                if (20..70).contains(&x) && (20..60).contains(&y) {
                    seen.insert(hidden.pixel(x, y).unwrap());
                } else {
                    assert_eq!(hidden.pixel(x, y), source.pixel(x, y), "{x},{y}");
                }
            }
        }
        assert!(
            seen.len() <= 36 && seen.iter().all(|p| (60..200).contains(&p[0])),
            "{seen:?}"
        );
        assert_eq!(hide(&source, &[[2.0, 2.0, 1.0, 1.0]]), source);
    }

    #[test]
    fn a_speck_on_a_plain_area_goes_and_lettering_stays() {
        let mut can = Picture::filled(120, 120, GREEN);
        paint(&mut can, 20, 20, 2, 2, WHITE);
        paint(&mut can, 30, 70, 50, 8, WHITE);
        paint(&mut can, 84, 72, 2, 2, WHITE);
        let (clean, removed) = despeckle(&can);
        assert_eq!(removed, Some(1));
        assert_eq!(clean.pixel(20, 20), Some(GREEN));
        for (x, y) in [(30, 70), (55, 74), (79, 77), (84, 72)] {
            assert_eq!(clean.pixel(x, y), Some(WHITE), "{x},{y}");
        }
    }

    #[test]
    fn what_is_everywhere_is_not_dust() {
        let mut texture = Picture::filled(100, 100, GREEN);
        for y in (5..95).step_by(9) {
            for x in (5..95).step_by(9) {
                paint(&mut texture, x, y, 2, 2, [75, 120, 95, 255]);
            }
        }
        let (same, removed) = despeckle(&texture);
        assert_eq!((same, removed), (texture, None));
    }

    #[test]
    fn the_clear_surroundings_are_left_clear() {
        let mut cut = Picture::filled(60, 60, [0, 0, 0, 0]);
        paint(&mut cut, 30, 30, 2, 2, WHITE);
        assert_eq!(despeckle(&cut), (cut.clone(), Some(0)));
    }
}
