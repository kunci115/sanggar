//! Every frame of an ad, handed on one at a time.

use crate::frame::shot;
use crate::raster::Picture;
use crate::storyboard::{Camera, Shot, Source, camera_at};

/// Everything an ad is made of.
pub struct Scene {
    /// The scene without the product.
    pub empty: Picture,
    /// The scene with the product standing in it, one per photo.
    pub stood: Vec<Picture>,
    /// Frames of the animated empty scene; may be empty.
    pub opening: Vec<Picture>,
    /// A transparent overlay per shot, where it has text.
    pub captions: Vec<Option<Picture>>,
    /// The shots, in order.
    pub shots: Vec<Shot>,
}

/// Frame `index` of shot `number`, drawn at `size`; `None` past the last shot.
///
/// # Complexity
/// O(p s) for p pixels and s taps of the filter.
pub fn frame(scene: &Scene, number: usize, index: u32, size: (u32, u32)) -> Option<Picture> {
    let wanted = scene.shots.get(number)?;
    let camera = camera_at(wanted, index);
    let mut made = match wanted.source {
        Source::Product(photo) => shot(scene.stood.get(photo)?, camera, size),
        Source::Opening => {
            let played = scene.opening.get(index as usize).or(scene.opening.last());
            match played {
                // The animation already moves; show it as it is.
                Some(clip) => shot(clip, WHOLE, size),
                None => shot(&scene.empty, camera, size),
            }
        }
    };
    if let Some(Some(caption)) = scene.captions.get(number) {
        let mut text = shot(caption, WHOLE, size);
        text.fade(index.min(FADE) as f32 / FADE as f32);
        made.over(&text, 0, 0);
    }
    Some(made)
}

/// Gives `sink` every frame in order, stopping at its first error.
///
/// # Complexity
/// O(f p s) for f frames.
pub fn render(
    scene: &Scene,
    size: (u32, u32),
    sink: &mut dyn FnMut(&Picture) -> Result<(), String>,
) -> Result<(), String> {
    for (number, wanted) in scene.shots.iter().enumerate() {
        for index in 0..wanted.frames {
            let made = frame(scene, number, index, size).ok_or("a shot has no picture")?;
            sink(&made)?;
        }
    }
    Ok(())
}

/// Frames a caption takes to appear.
const FADE: u32 = 8;

/// Everything of a picture.
const WHOLE: Camera = Camera {
    x: 0.5,
    y: 0.5,
    zoom: 1.0,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(v: u8) -> Picture {
        Picture::filled(18, 32, [v, v, v, 255])
    }

    fn scene(opening: Vec<Picture>) -> Scene {
        let all = Camera {
            x: 0.5,
            y: 0.5,
            zoom: 1.0,
        };
        let shot = |frames, source| Shot {
            frames,
            source,
            from: all,
            to: all,
        };
        Scene {
            empty: flat(10),
            stood: vec![flat(20), flat(30)],
            opening,
            captions: vec![None, Some(Picture::filled(18, 32, [255, 255, 255, 255]))],
            shots: vec![shot(3, Source::Opening), shot(10, Source::Product(1))],
        }
    }

    fn greys(scene: &Scene) -> Vec<u8> {
        let mut seen = Vec::new();
        render(scene, (9, 16), &mut |f| {
            assert_eq!((f.width(), f.height()), (9, 16));
            seen.push(f.pixel(4, 8).unwrap()[0]);
            Ok(())
        })
        .unwrap();
        seen
    }

    #[test]
    fn each_shot_shows_its_source_and_its_text_fades_in() {
        let seen = greys(&scene(Vec::new()));
        assert_eq!(seen.len(), 13);
        assert_eq!(&seen[..3], &[10, 10, 10]);
        assert_eq!(seen[3], 30);
        assert!(seen[7] > 100 && seen[7] < 180, "{}", seen[7]);
        assert_eq!(&seen[11..], &[255, 255]);
    }

    #[test]
    fn an_animated_opening_plays_and_holds_its_last_frame() {
        let seen = greys(&scene(vec![flat(100), flat(110)]));
        assert_eq!(&seen[..3], &[100, 110, 110]);
    }

    #[test]
    fn a_failing_sink_stops_the_work() {
        let mut calls = 0;
        let result = render(&scene(Vec::new()), (9, 16), &mut |_| {
            calls += 1;
            Err("disk full".into())
        });
        assert_eq!((result, calls), (Err("disk full".to_owned()), 1));
        assert!(frame(&scene(Vec::new()), 9, 0, (9, 16)).is_none());
    }
}
