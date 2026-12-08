//! Preparing a product cutout: hiding what must not be published, removing dust.

use crate::raster::{Picture, soften};
use crate::storyboard::Area;

/// A box in fractions of a picture: left, top, width, height.
pub type Patch = [f32; 4];

/// Turns each patch into a coarse mosaic, so that a code or a number in it cannot be read
/// back. Nothing outside the patches changes.
///
/// # Complexity
/// O(p) for p pixels inside the patches.
pub fn hide(picture: &Picture, patches: &[Patch]) -> Picture {
    let mut made = picture.clone();
    let (full_w, full_h) = (picture.width() as f32, picture.height() as f32);
    for &[x, y, wide, high] in patches {
        let left = (x * full_w).round().clamp(0.0, full_w);
        let top = (y * full_h).round().clamp(0.0, full_h);
        let right = ((x + wide) * full_w).round().clamp(left, full_w);
        let bottom = ((y + high) * full_h).round().clamp(top, full_h);
        let (width, height) = ((right - left) as u32, (bottom - top) as u32);
        if width == 0 || height == 0 {
            continue;
        }
        // Down to a handful of cells, then back up as flat squares.
        let area = Area {
            x: left,
            y: top,
            width: width as f32,
            height: height as f32,
        };
        let cells = picture.resample(area, 6.min(width), 6.min(height));
        for row in 0..height {
            for column in 0..width {
                let cell = cells.pixel(
                    column * cells.width() / width,
                    row * cells.height() / height,
                );
                let (px, py) = (left as u32 + column, top as u32 + row);
                if let (Some([r, g, b, _]), Some([.., a])) = (cell, picture.pixel(px, py)) {
                    made.set(px, py, [r, g, b, a]);
                }
            }
        }
    }
    made
}

/// The picture without isolated bright specks on plain areas, and how many were removed.
/// If that would touch more than 2% of the product, nothing is changed and `None` is
/// returned instead of a count: it is then not dust.
///
/// # Complexity
/// O(p) for p pixels.
pub fn despeckle(picture: &Picture) -> (Picture, Option<usize>) {
    let width = picture.width() as usize;
    let pixels = picture.data().as_chunks::<4>().0;
    let grey: Vec<u8> = pixels
        .iter()
        .map(|&[r, g, b, _]| {
            ((u32::from(r) * 30 + u32::from(g) * 59 + u32::from(b) * 11) / 100) as u8
        })
        .collect();
    let mut around = grey.clone();
    soften(&mut around, width, 4);
    // Brighter than its neighbourhood, and well inside the product.
    let mut odd: Vec<bool> = grey
        .iter()
        .zip(&around)
        .zip(pixels)
        .map(|((&g, &m), p)| p[3] > 250 && g.saturating_sub(m) > 20)
        .collect();
    let solid = pixels.iter().filter(|p| p[3] > 250).count();
    let mut seen = vec![false; odd.len()];
    let mut made = picture.clone();
    let (mut removed, mut touched) = (0, 0);
    for start in 0..odd.len() {
        if !odd.get(start).copied().unwrap_or(false) || seen.get(start).copied().unwrap_or(true) {
            continue;
        }
        let speck = gather(&odd, &mut seen, width, start);
        let Some((left, top, right, bottom)) = bounds(&speck, width) else {
            continue;
        };
        if speck.len() < 3 || speck.len() > 90 || right - left > 14 || bottom - top > 14 {
            continue;
        }
        // The ring around it must be one plain colour.
        let mut ring: Vec<(u8, [u8; 4])> = Vec::new();
        for y in top.saturating_sub(12)..=bottom + 12 {
            for x in left.saturating_sub(12)..=(right + 12).min(width.saturating_sub(1)) {
                let at = y * width + x;
                let inside = x + 3 >= left && x <= right + 3 && y + 3 >= top && y <= bottom + 3;
                if let (false, Some(&g), Some(&p)) = (inside, grey.get(at), pixels.get(at))
                    && p[3] > 250
                {
                    ring.push((g, p));
                }
            }
        }
        ring.sort_unstable_by_key(|(g, _)| *g);
        let at = |share: usize| {
            ring.get(ring.len().saturating_sub(1) * share / 100)
                .map(|r| r.0)
        };
        let (Some(low), Some(high)) = (at(5), at(95)) else {
            continue;
        };
        if ring.len() < 50 || high.saturating_sub(low) > 26 {
            continue;
        }
        let Some(&(_, fill)) = ring.get(ring.len() / 2) else {
            continue;
        };
        removed += 1;
        // One pixel around it too: a speck has a soft rim.
        for y in top.saturating_sub(2)..=bottom + 2 {
            for x in left.saturating_sub(2)..=right + 2 {
                let near = speck
                    .iter()
                    .any(|&i| (i % width).abs_diff(x) <= 2 && (i / width).abs_diff(y) <= 2);
                if near
                    && picture
                        .pixel(x as u32, y as u32)
                        .is_some_and(|p| p[3] > 250)
                {
                    made.set(x as u32, y as u32, fill);
                    touched += 1;
                }
            }
        }
    }
    odd.clear();
    if touched * 50 > solid {
        return (picture.clone(), None);
    }
    (made, Some(removed))
}

/// The odd pixels joined to `start`, marking them seen.
///
/// # Complexity
/// O(k) for k pixels joined.
fn gather(odd: &[bool], seen: &mut [bool], width: usize, start: usize) -> Vec<usize> {
    let mut found = vec![start];
    if let Some(mark) = seen.get_mut(start) {
        *mark = true;
    }
    let mut next = 0;
    while let Some(&at) = found.get(next) {
        next += 1;
        let (x, y) = (at % width, at / width);
        for ny in y.saturating_sub(1)..=y + 1 {
            for nx in x.saturating_sub(1)..=(x + 1).min(width.saturating_sub(1)) {
                let near = ny * width + nx;
                if odd.get(near) == Some(&true)
                    && let Some(mark) = seen.get_mut(near)
                    && !*mark
                {
                    *mark = true;
                    found.push(near);
                }
            }
        }
    }
    found
}

/// Left, top, right and bottom of a set of pixels.
///
/// # Complexity
/// O(k).
fn bounds(speck: &[usize], width: usize) -> Option<(usize, usize, usize, usize)> {
    let xs = || speck.iter().map(|i| i % width);
    let ys = || speck.iter().map(|i| i / width);
    Some((xs().min()?, ys().min()?, xs().max()?, ys().max()?))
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
