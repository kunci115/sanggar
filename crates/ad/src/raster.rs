//! Pictures in memory: resampling, layering, blurring.

use crate::storyboard::Area;

/// An RGBA picture, rows from the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

impl Picture {
    /// A picture from raw RGBA bytes; `None` unless the length fits the size.
    ///
    /// # Complexity
    /// O(1).
    pub fn new(width: u32, height: u32, data: Vec<u8>) -> Option<Self> {
        let _ = (width, height, data);
        None
    }

    /// One colour everywhere.
    ///
    /// # Complexity
    /// O(p) for p pixels.
    pub fn filled(width: u32, height: u32, colour: [u8; 4]) -> Self {
        let _ = colour;
        Self {
            width,
            height,
            data: Vec::new(),
        }
    }

    /// Width in pixels.
    ///
    /// # Complexity
    /// O(1).
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    ///
    /// # Complexity
    /// O(1).
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The raw bytes.
    ///
    /// # Complexity
    /// O(1).
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// The pixel at (`x`, `y`), if inside.
    ///
    /// # Complexity
    /// O(1).
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        let _ = (x, y);
        None
    }

    /// `area` of this picture drawn at `width` by `height`.
    ///
    /// # Complexity
    /// O(p s) for p pixels read and written and s taps of the filter.
    pub fn resample(&self, area: Area, width: u32, height: u32) -> Self {
        let _ = area;
        Self::filled(width, height, [0; 4])
    }

    /// Lays `top` over this picture with its corner at (`x`, `y`), which may be outside.
    ///
    /// # Complexity
    /// O(p) for p pixels of `top`.
    pub fn over(&mut self, top: &Self, x: i64, y: i64) {
        let _ = (top, x, y);
    }

    /// Shrinks the opaque part by `radius` pixels, dropping a light fringe.
    ///
    /// # Complexity
    /// O(p r) for p pixels and radius r.
    pub fn erode_alpha(&mut self, radius: u32) {
        let _ = radius;
    }
}

/// Softens one channel of `width` pixels a row with three box blurs, close to a Gaussian.
///
/// # Complexity
/// O(p) for p pixels, whatever the radius.
pub fn soften(plane: &mut [u8], width: usize, radius: usize) {
    let _ = (plane, width, radius);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: f32, y: f32, width: f32, height: f32) -> Area {
        Area {
            x,
            y,
            width,
            height,
        }
    }

    fn ramp(width: u32, height: u32) -> Picture {
        let data = (0..width * height)
            .flat_map(|i| [(i % 251) as u8, (i % 13) as u8, (i % 7) as u8, 255])
            .collect();
        Picture::new(width, height, data).unwrap()
    }

    #[test]
    fn the_bytes_must_fit_the_size() {
        assert!(Picture::new(2, 2, vec![0; 16]).is_some());
        assert!(Picture::new(2, 2, vec![0; 15]).is_none());
        assert_eq!(
            Picture::filled(3, 2, [9, 8, 7, 6]).pixel(2, 1),
            Some([9, 8, 7, 6])
        );
        assert_eq!(Picture::filled(3, 2, [0; 4]).pixel(3, 0), None);
    }

    #[test]
    fn resampling_at_the_same_size_changes_nothing() {
        let source = ramp(17, 11);
        assert_eq!(source.resample(area(0.0, 0.0, 17.0, 11.0), 17, 11), source);
        let part = source.resample(area(3.0, 2.0, 5.0, 4.0), 5, 4);
        assert_eq!(part.pixel(0, 0), source.pixel(3, 2));
        assert_eq!(part.pixel(4, 3), source.pixel(7, 5));
    }

    #[test]
    fn a_half_pixel_move_mixes_neighbours() {
        let source = Picture::new(
            4,
            1,
            [0, 100, 200, 40]
                .iter()
                .flat_map(|&v| [v, v, v, 255])
                .collect(),
        )
        .unwrap();
        let moved = source.resample(area(0.5, 0.0, 3.0, 1.0), 3, 1);
        assert_eq!(
            [0, 1, 2].map(|x| moved.pixel(x, 0).unwrap()[0]),
            [50, 150, 120]
        );
    }

    #[test]
    fn shrinking_averages_instead_of_skipping() {
        let stripes = (0..64u32)
            .flat_map(|i| {
                if i % 2 == 0 {
                    [0, 0, 0, 255]
                } else {
                    [254, 254, 254, 255]
                }
            })
            .collect();
        let small =
            Picture::new(64, 1, stripes)
                .unwrap()
                .resample(area(0.0, 0.0, 64.0, 1.0), 16, 1);
        for x in 1..15 {
            let v = small.pixel(x, 0).unwrap()[0];
            assert!((120..=134).contains(&v), "{x}: {v}");
        }
    }

    #[test]
    fn clear_pixels_do_not_darken_an_edge() {
        let source = Picture::new(2, 1, vec![200, 200, 200, 255, 0, 0, 0, 0]).unwrap();
        let mixed = source.resample(area(0.5, 0.0, 1.0, 1.0), 1, 1);
        assert_eq!(mixed.pixel(0, 0), Some([200, 200, 200, 128]));
    }

    #[test]
    fn layering_respects_alpha_and_the_edges() {
        let mut base = Picture::filled(3, 3, [10, 10, 10, 255]);
        base.over(&Picture::filled(2, 2, [110, 110, 110, 255]), -1, -1);
        assert_eq!(base.pixel(0, 0), Some([110, 110, 110, 255]));
        assert_eq!(base.pixel(1, 1), Some([10, 10, 10, 255]));
        base.over(&Picture::filled(9, 9, [255, 255, 255, 0]), 0, 0);
        assert_eq!(base.pixel(2, 2), Some([10, 10, 10, 255]));
        base.over(&Picture::filled(1, 1, [210, 210, 210, 128]), 2, 2);
        assert_eq!(base.pixel(2, 2), Some([110, 110, 110, 255]));
    }

    #[test]
    fn eroding_peels_the_rim() {
        let mut block = Picture::filled(7, 7, [5, 5, 5, 0]);
        block.over(&Picture::filled(5, 5, [5, 5, 5, 255]), 1, 1);
        block.erode_alpha(1);
        assert_eq!(block.pixel(1, 3).unwrap()[3], 0);
        assert_eq!(block.pixel(2, 3).unwrap()[3], 255);
        assert_eq!(block.pixel(4, 4).unwrap()[3], 255);
    }

    #[test]
    fn softening_keeps_flat_areas_and_spreads_edges() {
        let mut flat = vec![77u8; 20 * 20];
        soften(&mut flat, 20, 3);
        assert!(flat.iter().all(|&v| v == 77));
        let mut step: Vec<u8> = (0..40).map(|x| if x < 20 { 0 } else { 200 }).collect();
        soften(&mut step, 40, 2);
        assert!(step[19] > 60 && step[19] < 140, "{}", step[19]);
        assert_eq!((step[0], step[39]), (0, 200));
    }
}
