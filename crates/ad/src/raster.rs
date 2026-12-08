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
        let expected = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        (data.len() == expected && expected > 0).then_some(Self {
            width,
            height,
            data,
        })
    }

    /// One colour everywhere.
    ///
    /// # Complexity
    /// O(p) for p pixels.
    pub fn filled(width: u32, height: u32, colour: [u8; 4]) -> Self {
        Self {
            width,
            height,
            data: colour.repeat(width as usize * height as usize),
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
        if x >= self.width || y >= self.height {
            return None;
        }
        let at = (y as usize * self.width as usize + x as usize) * 4;
        self.data.get(at..at + 4)?.try_into().ok()
    }

    /// Replaces the pixel at (`x`, `y`), if inside.
    ///
    /// # Complexity
    /// O(1).
    pub fn set(&mut self, x: u32, y: u32, colour: [u8; 4]) {
        if x >= self.width || y >= self.height {
            return;
        }
        let at = (y as usize * self.width as usize + x as usize) * 4;
        if let Some(pixel) = self.data.get_mut(at..at + 4) {
            pixel.copy_from_slice(&colour);
        }
    }

    /// `area` of this picture drawn at `width` by `height`, with a triangle filter that
    /// widens when shrinking. Colours are weighted by their alpha.
    ///
    /// # Complexity
    /// O(p s) for p pixels read and written and s taps of the filter.
    pub fn resample(&self, area: Area, width: u32, height: u32) -> Self {
        let mut out = Self::filled(width, height, [0; 4]);
        let across = taps(area.x, area.width, width, self.width);
        let down = taps(area.y, area.height, height, self.height);
        let stride = width as usize * 4;
        if stride == 0 || down.is_empty() {
            return out;
        }
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        let band = down.len().div_ceil(threads).max(1);
        std::thread::scope(|scope| {
            for (rows, taps) in out.data.chunks_mut(stride * band).zip(down.chunks(band)) {
                let across = &across;
                scope.spawn(move || self.resample_rows(rows, across, taps));
            }
        });
        out
    }

    /// Fills the output rows described by `down`: across first, then down.
    ///
    /// # Complexity
    /// O((s w + r w) t) for s source rows, r output rows of w pixels and t taps.
    fn resample_rows(&self, out: &mut [u8], across: &[Tap], down: &[Tap]) {
        let first = down.iter().map(|t| t.first).min().unwrap_or(0);
        let end = down
            .iter()
            .map(|t| t.first + t.weights.len())
            .max()
            .unwrap_or(0);
        let narrow: Vec<Vec<[f32; 4]>> = self
            .data
            .chunks_exact(self.width as usize * 4)
            .skip(first)
            .take(end - first)
            .map(|row| {
                across
                    .iter()
                    .map(|tap| {
                        let mut sum = [0.0f32; 4];
                        let pixels = row.as_chunks::<4>().0.iter().skip(tap.first);
                        for (&[r, g, b, a], weight) in pixels.zip(&tap.weights) {
                            let alpha = f32::from(a) * weight;
                            sum[0] += f32::from(r) * alpha;
                            sum[1] += f32::from(g) * alpha;
                            sum[2] += f32::from(b) * alpha;
                            sum[3] += alpha;
                        }
                        sum
                    })
                    .collect()
            })
            .collect();
        for (row, tap) in out.chunks_exact_mut(across.len() * 4).zip(down) {
            let mut sums = vec![[0.0f32; 4]; across.len()];
            for (source, weight) in narrow.iter().skip(tap.first - first).zip(&tap.weights) {
                for (sum, value) in sums.iter_mut().zip(source) {
                    for (total, part) in sum.iter_mut().zip(value) {
                        *total += part * weight;
                    }
                }
            }
            for (pixel, [r, g, b, a]) in row.as_chunks_mut::<4>().0.iter_mut().zip(sums) {
                let colour = |v: f32| if a > 0.0 { byte(v / a) } else { 0 };
                *pixel = [colour(r), colour(g), colour(b), byte(a)];
            }
        }
    }

    /// Lays `top` over this picture with its corner at (`x`, `y`), which may be outside.
    ///
    /// # Complexity
    /// O(p) for p pixels of `top`.
    pub fn over(&mut self, top: &Self, x: i64, y: i64) {
        let width = i64::from(self.width);
        let skip_x = (-x).max(0) as usize;
        let start_x = x.max(0);
        if start_x >= width || top.width == 0 {
            return;
        }
        let rows = top.data.chunks_exact(top.width as usize * 4);
        for (row, source) in rows.enumerate() {
            let Ok(target) = usize::try_from(y + row as i64) else {
                continue;
            };
            let Some(line) = self.data.chunks_exact_mut(width as usize * 4).nth(target) else {
                break;
            };
            let under = line
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .skip(start_x as usize);
            for (below, above) in under.zip(source.as_chunks::<4>().0.iter().skip(skip_x)) {
                blend(below, above);
            }
        }
    }

    /// Makes the whole picture `share` as opaque.
    ///
    /// # Complexity
    /// O(p) for p pixels.
    pub fn fade(&mut self, share: f32) {
        for pixel in self.data.as_chunks_mut::<4>().0 {
            pixel[3] = byte(f32::from(pixel[3]) * share);
        }
    }

    /// Shrinks the opaque part by `radius` pixels, dropping a light fringe.
    ///
    /// # Complexity
    /// O(p r) for p pixels and radius r.
    pub fn erode_alpha(&mut self, radius: u32) {
        let width = self.width as usize;
        let radius = radius as usize;
        if width == 0 || radius == 0 {
            return;
        }
        let mut alpha: Vec<u8> = self.data.iter().skip(3).step_by(4).copied().collect();
        for row in alpha.chunks_exact_mut(width) {
            let low = lowest(row, radius);
            row.copy_from_slice(&low);
        }
        for x in 0..width {
            let column: Vec<u8> = alpha.iter().skip(x).step_by(width).copied().collect();
            let low = lowest(&column, radius);
            for (cell, value) in alpha.iter_mut().skip(x).step_by(width).zip(low) {
                *cell = value;
            }
        }
        for (pixel, value) in self.data.as_chunks_mut::<4>().0.iter_mut().zip(alpha) {
            pixel[3] = value;
        }
    }
}

/// The source pixels one output pixel is made of.
struct Tap {
    first: usize,
    weights: Vec<f32>,
}

/// The taps for `count` output pixels covering `length` source pixels from `start`; the
/// edge pixels repeat beyond the edges. Weights add up to 1.
///
/// # Complexity
/// O(c s) for c output pixels and s taps each.
fn taps(start: f32, length: f32, count: u32, size: u32) -> Vec<Tap> {
    if size == 0 {
        return Vec::new();
    }
    let scale = length / count.max(1) as f32;
    let support = scale.max(1.0);
    let last = i64::from(size) - 1;
    (0..count)
        .map(|i| {
            let centre = start + (i as f32 + 0.5) * scale - 0.5;
            let (low, high) = (
                (centre - support).ceil() as i64,
                (centre + support).floor() as i64,
            );
            let first = low.clamp(0, last);
            let mut weights = vec![0.0f32; (high.clamp(0, last) - first + 1).max(1) as usize];
            let mut total = 0.0;
            for source in low..=high {
                let weight = (1.0 - (source as f32 - centre).abs() / support).max(0.0);
                if let Some(slot) = weights.get_mut((source.clamp(0, last) - first) as usize) {
                    *slot += weight;
                    total += weight;
                }
            }
            for weight in &mut weights {
                *weight /= total.max(f32::EPSILON);
            }
            Tap {
                first: first as usize,
                weights,
            }
        })
        .collect()
}

/// Rounds into a byte.
///
/// # Complexity
/// O(1).
fn byte(value: f32) -> u8 {
    (value + 0.5).clamp(0.0, 255.0) as u8
}

/// Puts one RGBA pixel over another.
///
/// # Complexity
/// O(1).
fn blend(below: &mut [u8; 4], above: &[u8; 4]) {
    let ([br, bg, bb, ba], [r, g, b, a]) = (below, above);
    match *a {
        0 => {}
        255 => (*br, *bg, *bb, *ba) = (*r, *g, *b, 255),
        _ => {
            let top = f32::from(*a) / 255.0;
            let rest = f32::from(*ba) / 255.0 * (1.0 - top);
            let both = top + rest;
            let mix = |u: u8, o: u8| byte((f32::from(o) * top + f32::from(u) * rest) / both);
            (*br, *bg, *bb) = (mix(*br, *r), mix(*bg, *g), mix(*bb, *b));
            *ba = byte(both * 255.0);
        }
    }
}

/// Each value replaced by the lowest within `radius` of it.
///
/// # Complexity
/// O(n r).
fn lowest(line: &[u8], radius: usize) -> Vec<u8> {
    (0..line.len())
        .map(|i| {
            let from = i.saturating_sub(radius);
            let window = line.iter().skip(from).take(i + radius + 1 - from);
            window.copied().min().unwrap_or(0)
        })
        .collect()
}

/// One box blur of a line, the ends repeating.
///
/// # Complexity
/// O(n + r), by keeping a running sum.
fn box_line(line: &[u8], radius: usize) -> Vec<u8> {
    let (Some(&head), Some(&tail)) = (line.first(), line.last()) else {
        return Vec::new();
    };
    let count = 2 * radius + 1;
    // The padded line: radius copies of each end around it, and one more to slide onto.
    let padded: Vec<u8> = std::iter::repeat_n(head, radius)
        .chain(line.iter().copied())
        .chain(std::iter::repeat_n(tail, radius + 1))
        .collect();
    let mut sum: usize = padded.iter().take(count).map(|&v| usize::from(v)).sum();
    let leaving = padded.iter();
    let entering = padded.iter().skip(count);
    leaving
        .zip(entering)
        .take(line.len())
        .map(|(&out, &into)| {
            let mean = ((sum + count / 2) / count) as u8;
            sum = sum + usize::from(into) - usize::from(out);
            mean
        })
        .collect()
}

/// Softens one channel of `width` pixels a row with three box blurs, close to a Gaussian.
///
/// # Complexity
/// O(p) for p pixels, whatever the radius.
pub fn soften(plane: &mut [u8], width: usize, radius: usize) {
    if width == 0 || radius == 0 {
        return;
    }
    for _ in 0..3 {
        for row in plane.chunks_exact_mut(width) {
            let blurred = box_line(row, radius);
            row.copy_from_slice(&blurred);
        }
        for x in 0..width {
            let column: Vec<u8> = plane.iter().skip(x).step_by(width).copied().collect();
            let blurred = box_line(&column, radius);
            for (cell, value) in plane.iter_mut().skip(x).step_by(width).zip(blurred) {
                *cell = value;
            }
        }
    }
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
