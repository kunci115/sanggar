//! The shots of an ad and how the camera moves within each.

/// Frames per second of an ad.
pub const FPS: u32 = 24;

/// Width over height of an ad.
pub const ASPECT: f32 = 9.0 / 16.0;

/// A point of view on the master picture, in fractions of its width and height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    /// Centre, across.
    pub x: f32,
    /// Centre, down.
    pub y: f32,
    /// Width of the view as a share of the master's width.
    pub zoom: f32,
}

/// What a shot shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The empty scene, before the product appears.
    Opening,
    /// The product photographed from one side: an index into the photos.
    Product(usize),
}

/// One shot.
#[derive(Debug, Clone, PartialEq)]
pub struct Shot {
    /// Length in frames.
    pub frames: u32,
    /// What is shown.
    pub source: Source,
    /// Where the camera starts.
    pub from: Camera,
    /// Where it ends.
    pub to: Camera,
}

/// A rectangle in pixels of the master picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

/// The default 15 second ad for `photos` product pictures standing at `anchor`
/// (fractions of the master), `tall` being the product's height as a share of it.
///
/// # Complexity
/// O(1).
pub fn template(photos: usize, anchor: (f32, f32), tall: f32) -> Vec<Shot> {
    let _ = (photos, anchor, tall);
    Vec::new()
}

/// The camera at frame `index` of a shot, easing in and out.
///
/// # Complexity
/// O(1).
pub fn camera_at(shot: &Shot, index: u32) -> Camera {
    let _ = index;
    shot.from
}

/// The pixels a camera sees on a master of `width` by `height`, never outside it.
///
/// # Complexity
/// O(1).
pub fn view(camera: Camera, width: u32, height: u32) -> Area {
    let _ = (camera, width, height);
    Area {
        x: 0.0,
        y: 0.0,
        width: 0.0,
        height: 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_ad_lasts_fifteen_seconds() {
        let shots = template(3, (0.5, 0.65), 0.32);
        assert_eq!(shots.iter().map(|s| s.frames).sum::<u32>(), 15 * FPS);
        assert_eq!(shots[0].source, Source::Opening);
    }

    #[test]
    fn every_photo_is_shown_and_none_is_invented() {
        for photos in 1..=5 {
            let shown: Vec<usize> = template(photos, (0.5, 0.65), 0.32)
                .iter()
                .filter_map(|s| match s.source {
                    Source::Product(n) => Some(n),
                    Source::Opening => None,
                })
                .collect();
            assert!(shown.iter().all(|&n| n < photos), "{photos}: {shown:?}");
            for n in 0..photos.min(3) {
                assert!(shown.contains(&n), "{photos}: {shown:?}");
            }
        }
        assert!(template(0, (0.5, 0.65), 0.32).is_empty());
    }

    #[test]
    fn the_camera_starts_and_ends_where_told_and_eases() {
        let from = Camera {
            x: 0.5,
            y: 0.5,
            zoom: 1.0,
        };
        let to = Camera {
            x: 0.7,
            y: 0.5,
            zoom: 0.5,
        };
        let shot = Shot {
            frames: 49,
            source: Source::Opening,
            from,
            to,
        };
        assert_eq!(camera_at(&shot, 0), from);
        assert_eq!(camera_at(&shot, 48), to);
        assert_eq!(camera_at(&shot, 500), to);
        assert!((camera_at(&shot, 24).x - 0.6).abs() < 1e-4);
        let first = camera_at(&shot, 1).x - from.x;
        let middle = camera_at(&shot, 25).x - camera_at(&shot, 24).x;
        assert!(first < middle / 4.0, "{first} {middle}");
    }

    #[test]
    fn the_view_is_vertical_and_stays_on_the_master() {
        for (x, y, zoom) in [(0.0, 0.0, 0.4), (1.0, 1.0, 0.7), (0.5, 0.5, 3.0)] {
            let area = view(Camera { x, y, zoom }, 2160, 3840);
            assert!((area.width / area.height - ASPECT).abs() < 1e-4, "{area:?}");
            assert!(area.x >= 0.0 && area.y >= 0.0, "{area:?}");
            assert!(area.x + area.width <= 2160.01, "{area:?}");
            assert!(area.y + area.height <= 3840.01, "{area:?}");
        }
        let all = view(
            Camera {
                x: 0.5,
                y: 0.5,
                zoom: 1.0,
            },
            2160,
            3840,
        );
        assert_eq!((all.width, all.height), (2160.0, 3840.0));
    }
}
