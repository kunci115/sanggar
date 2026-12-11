//! Filling the texels of a picture that no surface reached, from the ones around them, with the
//! fast marching method of Telea ("An Image Inpainting Technique Based on the Fast Marching
//! Method", 2004), as WanGP's baker does with OpenCV.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Where a texel stands in the march.
#[derive(Clone, Copy, PartialEq)]
enum State {
    /// It has a value to give.
    Known,
    /// It is on the edge of the known part and waits in the queue.
    Band,
    /// The march has not come to it.
    Inside,
}

/// A distance that can be ordered: the bits of a non-negative `f32` order as the number does.
///
/// # Complexity
/// O(1).
fn order(t: f32) -> u32 {
    t.max(0.0).to_bits()
}

/// Fills every texel where `known` is false, working inward from the known ones in order of their
/// distance from them. A texel takes the average of the known texels within `radius`, each
/// weighted by how near it is, how much it lies along the way the march came, and how close its
/// distance is to the texel's own. `pixels` holds `channels` bytes per texel, row by row, `side`
/// texels wide.
///
/// # Complexity
/// O(s² log s · r²) for s² texels and radius r: each texel is queued once and reads at most the
/// texels of a disc of radius r.
pub fn telea(pixels: &mut [u8], known: &mut [bool], side: usize, channels: usize, radius: f32) {
    let total = side * side;
    if pixels.len() != total * channels || known.len() != total || !known.iter().any(|&k| k) {
        return;
    }
    let reach = radius.ceil().max(1.0) as i64;
    let mut state: Vec<State> = known
        .iter()
        .map(|&k| if k { State::Known } else { State::Inside })
        .collect();
    let mut distance = vec![if side == 0 { 0.0 } else { 1.0e6f32 }; total];
    let mut queue = BinaryHeap::new();
    let near = |i: usize| {
        let (x, y) = ((i % side) as i64, (i / side) as i64);
        [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
            .into_iter()
            .filter(move |&(nx, ny)| nx >= 0 && ny >= 0 && nx < side as i64 && ny < side as i64)
            .map(move |(nx, ny)| ny as usize * side + nx as usize)
    };
    for i in 0..total {
        if state[i] == State::Known {
            distance[i] = 0.0;
        }
    }
    for i in 0..total {
        if state[i] == State::Inside && near(i).any(|j| state[j] == State::Known) {
            distance[i] = 1.0;
            fill(
                pixels, &state, &distance, side, channels, radius, reach, i, 1.0,
            );
            state[i] = State::Band;
            queue.push(Reverse((order(1.0), i)));
        }
    }
    // The distance of a texel from its two nearest known neighbours along one axis, as the
    // eikonal equation gives it.
    let solve = |distance: &[f32], state: &[State], a: usize, b: usize| {
        let (known_a, known_b) = (state[a] == State::Known, state[b] == State::Known);
        match (known_a, known_b) {
            (true, true) => {
                let (da, db) = (distance[a], distance[b]);
                let delta = da - db;
                if delta.abs() >= 1.0 {
                    da.min(db) + 1.0
                } else {
                    (da + db + (2.0 - delta * delta).sqrt()) * 0.5
                }
            }
            (true, false) => distance[a] + 1.0,
            (false, true) => distance[b] + 1.0,
            (false, false) => 1.0e6,
        }
    };
    while let Some(Reverse((_, i))) = queue.pop() {
        if state[i] == State::Known {
            continue;
        }
        state[i] = State::Known;
        known[i] = true;
        let (x, y) = ((i % side) as i64, (i / side) as i64);
        let _ = (x, y);
        let at = |cx: i64, cy: i64| {
            (cx >= 0 && cy >= 0 && cx < side as i64 && cy < side as i64)
                .then(|| cy as usize * side + cx as usize)
        };
        for j in near(i) {
            if state[j] != State::Inside {
                continue;
            }
            let (jx, jy) = ((j % side) as i64, (j / side) as i64);
            let pair = |dx: i64, dy: i64| {
                (
                    at(jx - dx, jy - dy).unwrap_or(i),
                    at(jx + dx, jy + dy).unwrap_or(i),
                )
            };
            let (h0, h1) = pair(1, 0);
            let (v0, v1) = pair(0, 1);
            let t = solve(&distance, &state, h0, h1).min(solve(&distance, &state, v0, v1));
            distance[j] = t;
            fill(
                pixels, &state, &distance, side, channels, radius, reach, j, t,
            );
            state[j] = State::Band;
            queue.push(Reverse((order(t), j)));
        }
    }
}

/// Gives texel `j`, whose distance is `t`, the weighted average of the known texels around it.
///
/// # Complexity
/// O(r²·c) for radius r and c channels.
#[allow(clippy::too_many_arguments)]
fn fill(
    pixels: &mut [u8],
    state: &[State],
    distance: &[f32],
    side: usize,
    channels: usize,
    radius: f32,
    reach: i64,
    j: usize,
    t: f32,
) {
    let (jx, jy) = ((j % side) as i64, (j / side) as i64);
    let gradient = |dx: i64, dy: i64| {
        let value = |cx: i64, cy: i64| {
            if cx < 0 || cy < 0 || cx >= side as i64 || cy >= side as i64 {
                return None;
            }
            let k = cy as usize * side + cx as usize;
            (state[k] == State::Known).then_some(distance[k])
        };
        match (value(jx + dx, jy + dy), value(jx - dx, jy - dy)) {
            (Some(a), Some(b)) => (a - b) * 0.5,
            (Some(a), None) => a - t,
            (None, Some(b)) => t - b,
            (None, None) => 0.0,
        }
    };
    let slope = [gradient(1, 0), gradient(0, 1)];
    let (mut sum, mut weights) = (vec![0.0f32; channels], 0.0f32);
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            let (kx, ky) = (jx + dx, jy + dy);
            if kx < 0 || ky < 0 || kx >= side as i64 || ky >= side as i64 {
                continue;
            }
            let squared = (dx * dx + dy * dy) as f32;
            if squared == 0.0 || squared > radius * radius {
                continue;
            }
            let k = ky as usize * side + kx as usize;
            if state[k] != State::Known {
                continue;
            }
            let length = squared.sqrt();
            // Along the way the march came: the texel's own side of the edge counts for more.
            let direction = ((-(dx as f32)) * slope[0] + (-(dy as f32)) * slope[1]).abs() / length;
            let direction = if direction < 1.0e-6 {
                1.0e-6
            } else {
                direction
            };
            let level = 1.0 / (1.0 + (distance[k] - t).abs());
            let weight = direction * level / squared;
            for c in 0..channels {
                sum[c] += weight * f32::from(pixels[k * channels + c]);
            }
            weights += weight;
        }
    }
    if weights > 0.0 {
        for c in 0..channels {
            pixels[j * channels + c] = (sum[c] / weights + 0.5).clamp(0.0, 255.0) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_texels_take_the_colour_of_the_known_ones_beside_them() {
        let side = 8;
        let mut pixels = vec![0u8; side * side];
        let mut known = vec![false; side * side];
        for y in 0..side {
            for x in 0..3 {
                pixels[y * side + x] = 200;
                known[y * side + x] = true;
            }
        }
        telea(&mut pixels, &mut known, side, 1, 3.0);
        assert!(known.iter().all(|&k| k), "every texel was filled");
        assert!(pixels.iter().all(|&p| p == 200), "one flat colour spreads");
    }

    #[test]
    fn two_colours_meet_in_the_middle_and_an_empty_picture_stays_empty() {
        let side = 9;
        let mut pixels = vec![0u8; side * side];
        let mut known = vec![false; side * side];
        for y in 0..side {
            pixels[y * side] = 0;
            known[y * side] = true;
            pixels[y * side + side - 1] = 250;
            known[y * side + side - 1] = true;
        }
        telea(&mut pixels, &mut known, side, 1, 3.0);
        let row = &pixels[4 * side..5 * side];
        assert!(row[1] < row[4] && row[4] < row[7], "a ramp: {row:?}");
        let mut empty = vec![7u8; 4];
        let mut none = vec![false; 4];
        telea(&mut empty, &mut none, 2, 1, 3.0);
        assert_eq!(empty, vec![7; 4], "nothing to copy from");
    }
}
