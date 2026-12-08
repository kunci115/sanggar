//! Standing the real product in a scene, and what the camera then sees.

use crate::raster::Picture;
use crate::storyboard::Camera;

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
    let _ = (cutout, anchor, tall);
    Picture::filled(scene.width(), scene.height(), [0; 4])
}

/// What `camera` sees of `master`, drawn at `size`.
///
/// # Complexity
/// O(p s) for p pixels and s taps of the filter.
pub fn shot(master: &Picture, camera: Camera, size: (u32, u32)) -> Picture {
    let _ = (master, camera);
    Picture::filled(size.0, size.1, [0; 4])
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
