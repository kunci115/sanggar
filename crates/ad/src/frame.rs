//! Standing the real product in a scene, and what the camera then sees.

use crate::raster::{Picture, soften};
use crate::storyboard::{Area, Camera, view};

/// Size of the picture a scene is composed on.
pub const MASTER: (u32, u32) = (2160, 3840);

/// Size of an ad.
pub const OUTPUT: (u32, u32) = (1080, 1920);

/// The scene with `cutout` standing on it: its foot centred on `anchor` (fractions of the
/// scene), `tall` being its height as a share of the scene's, with a contact shadow.
/// The product's own pixels are never recoloured.
///
/// # Complexity
/// O(p) for p pixels of the scene and the product.
pub fn stand(scene: &Picture, cutout: &Picture, anchor: (f32, f32), tall: f32) -> Picture {
    let mut made = scene.clone();
    // Four scene heights is already far past the frame; more would only cost memory.
    let height = (tall * scene.height() as f32)
        .round()
        .clamp(1.0, 4.0 * scene.height() as f32);
    let width = (height * cutout.width() as f32 / cutout.height().max(1) as f32)
        .round()
        .clamp(1.0, 4.0 * scene.width() as f32);
    let whole = Area {
        x: 0.0,
        y: 0.0,
        width: cutout.width() as f32,
        height: cutout.height() as f32,
    };
    let mut product = cutout.resample(whole, width as u32, height as u32);
    product.erode_alpha(2);
    let left = (anchor.0 * scene.width() as f32 - width / 2.0).round() as i64;
    let top = (anchor.1 * scene.height() as f32 - height).round() as i64;
    let foot = foot(&product);
    // A tight dark line where it touches, then a wider soft one.
    for (grow, down, strength, soft) in [(0.06, 0.022, 215, 0.006), (0.09, 0.075, 120, 0.022)] {
        let part = |share: f32| (share * height).round() as usize;
        let (shade, margin) = shadow(&foot, part(grow), part(down), part(soft), strength);
        made.over(&shade, left - margin, top - margin);
    }
    made.over(&product, left, top);
    made
}

/// For each column of the product, its lowest solid row.
///
/// # Complexity
/// O(p) for p pixels.
fn foot(product: &Picture) -> Vec<Option<usize>> {
    let width = product.width() as usize;
    let pixels = product.data().as_chunks::<4>().0;
    (0..width)
        .map(|x| {
            let column = pixels.iter().skip(x).step_by(width.max(1)).enumerate();
            column
                .filter(|(_, p)| p[3] > 128)
                .map(|(y, _)| y)
                .next_back()
        })
        .collect()
}

/// A dark picture, opaque from `grow` above to `down` below the foot, then softened. It
/// comes with the margin by which it overhangs the product on the left and the top.
///
/// # Complexity
/// O(p) for p pixels of the shadow.
fn shadow(
    foot: &[Option<usize>],
    grow: usize,
    down: usize,
    soft: usize,
    strength: u8,
) -> (Picture, i64) {
    let margin = grow + down + 3 * soft + 2;
    let width = foot.len() + 2 * margin;
    let rows = foot.iter().flatten().max().map_or(0, |&low| low) + 2 * margin;
    let mut plane = vec![0u8; width * rows];
    for (x, low) in foot.iter().enumerate() {
        let Some(low) = low else {
            continue;
        };
        let from = (low + margin).saturating_sub(grow);
        let column = plane.iter_mut().skip(x + margin).step_by(width);
        for cell in column.skip(from).take(grow + down + 1) {
            *cell = strength;
        }
    }
    soften(&mut plane, width, soft.max(1));
    let data = plane.iter().flat_map(|&a| [10, 6, 3, a]).collect();
    let picture = Picture::new(width as u32, rows as u32, data)
        .unwrap_or_else(|| Picture::filled(0, 0, [0; 4]));
    (picture, margin as i64)
}

/// What `camera` sees of `master`, drawn at `size`.
///
/// # Complexity
/// O(p s) for p pixels and s taps of the filter.
pub fn shot(master: &Picture, camera: Camera, size: (u32, u32)) -> Picture {
    let area = view(camera, master.width(), master.height());
    master.resample(area, size.0, size.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GREY: [u8; 4] = [150, 150, 150, 255];

    /// A 40x72 product whose every pixel differs from its neighbours.
    fn product() -> Picture {
        let data = (0..40u32 * 72)
            .flat_map(|i| {
                [
                    (i * 7 % 256) as u8,
                    (i * 3 % 256) as u8,
                    (i % 256) as u8,
                    255,
                ]
            })
            .collect();
        Picture::new(40, 72, data).unwrap()
    }

    #[test]
    fn the_product_keeps_its_own_pixels() {
        let scene = Picture::filled(200, 360, GREY);
        let product = product();
        let made = stand(&scene, &product, (0.5, 0.7), 0.2);
        assert_eq!((made.width(), made.height()), (200, 360));
        for y in 3..69 {
            for x in 3..37 {
                assert_eq!(made.pixel(80 + x, 180 + y), product.pixel(x, y), "{x},{y}");
            }
        }
    }

    #[test]
    fn it_casts_a_shadow_only_where_it_stands() {
        let scene = Picture::filled(200, 360, GREY);
        let made = stand(&scene, &product(), (0.5, 0.7), 0.2);
        let under = made.pixel(100, 252).unwrap();
        assert!(under[0] < 120 && under[3] == 255, "{under:?}");
        assert_eq!(made.pixel(100, 300), Some(GREY));
        assert_eq!(made.pixel(100, 60), Some(GREY));
        assert_eq!(made.pixel(10, 216), Some(GREY));
    }

    #[test]
    fn a_product_larger_than_the_scene_is_clipped_not_refused() {
        let scene = Picture::filled(60, 60, GREY);
        let made = stand(&scene, &product(), (0.0, 1.2), 3.0);
        assert_eq!((made.width(), made.height()), (60, 60));
    }

    #[test]
    fn a_shot_of_everything_is_the_scene() {
        let scene = Picture::filled(90, 160, GREY);
        let all = Camera {
            x: 0.5,
            y: 0.5,
            zoom: 1.0,
        };
        assert_eq!(shot(&scene, all, (90, 160)), scene);
        assert_eq!(shot(&scene, all, (45, 80)).width(), 45);
    }
}
