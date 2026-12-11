//! Cutting an object out of a plain background, so a model that wants a picture of one thing alone
//! can be given one.

use std::path::Path;

use image::{Rgb, RgbImage, Rgba, RgbaImage};

/// Makes the plain background around an object see-through. The colour of the background is the
/// commonest on the picture's border; every pixel that touches the border through pixels within
/// `tolerance` (the largest difference in any colour channel) of it is background. A white patch
/// inside the object, not joined to the border, stays.
///
/// # Complexity
/// O(w·h) in the pixels: each pixel is put on the queue at most once.
pub fn cut_out(picture: &RgbImage, tolerance: u8) -> RgbaImage {
    let (width, height) = picture.dimensions();
    let mut out = RgbaImage::new(width, height);
    if width == 0 || height == 0 {
        return out;
    }
    let border = |x: u32, y: u32| x == 0 || y == 0 || x + 1 == width || y + 1 == height;
    // The background colour is the commonest one on the border (an object may touch the border).
    let mut buckets: std::collections::HashMap<[u8; 3], ([u64; 3], u64)> =
        std::collections::HashMap::new();
    for (x, y, pixel) in picture.enumerate_pixels() {
        if border(x, y) {
            let entry = buckets.entry(pixel.0.map(|c| c >> 4)).or_default();
            for (s, c) in entry.0.iter_mut().zip(pixel.0) {
                *s += u64::from(c);
            }
            entry.1 += 1;
        }
    }
    let (sum, count) = buckets
        .into_iter()
        .max_by_key(|(key, (_, n))| (*n, *key))
        .map_or(([0; 3], 1), |(_, v)| v);
    let mean = sum.map(|s| u8::try_from(s / count.max(1)).unwrap_or(255));
    let like = |pixel: &Rgb<u8>| {
        pixel
            .0
            .iter()
            .zip(mean)
            .all(|(&c, m)| c.abs_diff(m) <= tolerance)
    };
    let index = |x: u32, y: u32| y as usize * width as usize + x as usize;
    let mut background = vec![false; width as usize * height as usize];
    let mut queue = Vec::new();
    for (x, y, pixel) in picture.enumerate_pixels() {
        if border(x, y) && like(pixel) && !background[index(x, y)] {
            background[index(x, y)] = true;
            queue.push((x, y));
        }
    }
    while let Some((x, y)) = queue.pop() {
        let near = [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ];
        for (nx, ny) in near {
            if nx >= width || ny >= height || background[index(nx, ny)] {
                continue;
            }
            if picture.get_pixel_checked(nx, ny).is_some_and(like) {
                background[index(nx, ny)] = true;
                queue.push((nx, ny));
            }
        }
    }
    for (x, y, pixel) in picture.enumerate_pixels() {
        let alpha = if background[index(x, y)] { 0 } else { 255 };
        out.put_pixel(x, y, Rgba([pixel.0[0], pixel.0[1], pixel.0[2], alpha]));
    }
    out
}

/// Reads the picture at `from`, cuts the object out of its background and writes the result as a
/// PNG at `to`. The share of the picture that is object, from 0 to 1.
///
/// # Complexity
/// O(w·h) in the pixels.
pub fn cut_out_file(from: &Path, to: &Path, tolerance: u8) -> Result<f32, String> {
    let picture = image::open(from).map_err(|e| e.to_string())?.to_rgb8();
    let cut = cut_out(&picture, tolerance);
    cut.save(to).map_err(|e| e.to_string())?;
    let kept = cut.pixels().filter(|p| p.0[3] > 0).count();
    Ok(kept as f32 / (cut.width() * cut.height()).max(1) as f32)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn the_background_goes_and_a_white_patch_inside_the_object_stays() {
        let mut picture = RgbImage::from_pixel(9, 9, Rgb([250, 250, 250]));
        for y in 2..7 {
            for x in 2..7 {
                picture.put_pixel(x, y, Rgb([20, 30, 40]));
            }
        }
        picture.put_pixel(4, 4, Rgb([250, 250, 250]));
        let cut = cut_out(&picture, 20);
        assert_eq!(cut.get_pixel(0, 0).0[3], 0, "the corner is background");
        assert_eq!(cut.get_pixel(3, 3).0[3], 255, "the object stays");
        assert_eq!(cut.get_pixel(4, 4).0[3], 255, "an enclosed patch stays");
        assert_eq!(cut_out(&RgbImage::new(0, 0), 20).dimensions(), (0, 0));
    }

    #[test]
    fn the_share_of_object_is_reported_for_a_file() {
        let dir = std::env::temp_dir().join(format!("sanggar-cut-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut picture = RgbImage::from_pixel(10, 10, Rgb([255, 255, 255]));
        for y in 0..10 {
            for x in 3..8 {
                picture.put_pixel(x, y, Rgb([0, 0, 0]));
            }
        }
        // A bar that touches the border on two sides: the white left and right are two spaces.
        picture.save(dir.join("in.png")).unwrap();
        let share = cut_out_file(&dir.join("in.png"), &dir.join("out.png"), 10).unwrap();
        assert!((share - 0.5).abs() < 1.0e-6, "{share}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
