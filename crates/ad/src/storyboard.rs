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
/// Without a photo there is no ad.
///
/// # Complexity
/// O(1).
pub fn template(photos: usize, anchor: (f32, f32), tall: f32) -> Vec<Shot> {
    if photos == 0 {
        return Vec::new();
    }
    let (x, base) = anchor;
    let at = |x: f32, y: f32, zoom: f32| Camera { x, y, zoom };
    let shot = |frames, source, from, to| Shot {
        frames,
        source,
        from,
        to,
    };
    let product = |n: usize| Source::Product(n % photos);
    let whole = at(0.5, 0.5, 1.0);
    // The view starts below the product's top quarter, where logos usually are.
    let label = |x: f32, times: f32| {
        let zoom = (tall * times).min(1.0);
        at(x, base - tall * 0.72 + zoom / 2.0, zoom)
    };
    // Wide enough that the product fills at most half the frame, with `room` of it left free
    // above the product for the text.
    let framed = |x: f32, zoom: f32, room: f32| {
        let zoom = zoom.max(tall * 2.0).min(1.0);
        at(x, base - tall + (0.5 - room) * zoom, zoom)
    };
    vec![
        shot(36, Source::Opening, whole, at(0.5, 0.5, 0.94)),
        shot(48, product(0), whole, framed(x, 0.70, 0.31)),
        shot(
            48,
            product(1),
            framed(x - 0.05, 0.66, 0.30),
            framed(x + 0.03, 0.64, 0.30),
        ),
        shot(36, product(2), framed(x, 0.62, 0.28), framed(x, 0.62, 0.34)),
        // The label, close up.
        shot(48, product(0), label(x - 0.02, 1.30), label(x + 0.02, 1.24)),
        shot(
            60,
            product(1),
            framed(x + 0.04, 0.66, 0.30),
            framed(x - 0.02, 0.60, 0.30),
        ),
        // The closing card pulls back.
        shot(84, product(0), framed(x, 0.76, 0.35), framed(x, 0.82, 0.35)),
    ]
}

/// The camera at frame `index` of a shot, easing in and out.
///
/// # Complexity
/// O(1).
pub fn camera_at(shot: &Shot, index: u32) -> Camera {
    let last = shot.frames.saturating_sub(1).max(1);
    if index >= last {
        return shot.to;
    }
    let t = index as f32 / last as f32;
    let eased = t * t * (3.0 - 2.0 * t);
    let between = |a: f32, b: f32| a + (b - a) * eased;
    Camera {
        x: between(shot.from.x, shot.to.x),
        y: between(shot.from.y, shot.to.y),
        zoom: between(shot.from.zoom, shot.to.zoom),
    }
}

/// The pixels a camera sees on a master of `width` by `height`, never outside it.
///
/// # Complexity
/// O(1).
pub fn view(camera: Camera, width: u32, height: u32) -> Area {
    let (full_w, full_h) = (width as f32, height as f32);
    let wide = (full_w * camera.zoom).clamp(1.0, full_w.min(full_h * ASPECT));
    let high = wide / ASPECT;
    Area {
        x: (camera.x * full_w - wide / 2.0).clamp(0.0, (full_w - wide).max(0.0)),
        y: (camera.y * full_h - high / 2.0).clamp(0.0, (full_h - high).max(0.0)),
        width: wide,
        height: high,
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

    #[test]
    fn the_product_appears_early_and_the_end_card_holds() {
        let shots = template(3, (0.5, 0.65), 0.32);
        assert!(shots[0].frames <= 36, "{}", shots[0].frames);
        assert!(shots.last().unwrap().frames >= 84);
    }

    #[test]
    fn the_close_up_starts_below_the_logo_and_keeps_the_foot() {
        // Cutting a logo in half looks like a mistake: skip the top quarter entirely.
        for tall in [0.2, 0.32, 0.5] {
            let (base, shots) = (0.65, template(3, (0.5, 0.65), tall));
            for camera in [shots[4].from, shots[4].to] {
                // On a 9:16 master the zoom is also the share of the height seen.
                let top = camera.y - camera.zoom / 2.0;
                assert!(top >= base - 0.76 * tall, "{tall}: {top}");
                assert!(top <= base - 0.60 * tall, "{tall}: {top}");
                assert!(camera.y + camera.zoom / 2.0 > base, "{tall}");
            }
        }
    }

    #[test]
    fn text_above_the_product_never_covers_it() {
        let base = 0.66;
        for tall in [0.2, 0.32, 0.38] {
            let shots = template(3, (0.5, base), tall);
            // Every product shot but the close-up has its text on top; the end card more.
            for (index, room) in [(1, 0.27), (2, 0.27), (3, 0.27), (5, 0.27), (6, 0.33)] {
                for camera in [shots[index].from, shots[index].to] {
                    let seen = view(camera, 2160, 3840);
                    let top = ((base - tall) * 3840.0 - seen.y) / seen.height;
                    let foot = (base * 3840.0 - seen.y) / seen.height;
                    assert!(top >= room, "shot {index}, tall {tall}: {top}");
                    assert!(foot <= 0.95, "shot {index}, tall {tall}: {foot}");
                }
            }
        }
    }
}
