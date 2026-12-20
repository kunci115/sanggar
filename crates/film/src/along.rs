//! Paths and the places along them. A path of points gives stations, each with the direction
//! across it and the direction up from it; copies of a part are then set at points an equal
//! distance apart. Nothing here builds a surface.

use crate::recipe::MOST_COPIES;
use crate::solid::{add, basis, cross, dot, scaled, sub, unit};

/// A place or a direction: x, y, z.
pub type Point = [f64; 3];

/// Where something stands on a path, the direction across the path, and the direction up from
/// it (away from the axis of a polar path).
pub type Station = (Point, Point, Point);

/// How many degrees of a polar path one step covers.
const ARC_STEP: f64 = 2.0;
/// How many steps round one span of a smooth path.
pub const SPAN_STEPS: usize = 8;

/// The stations of a path of points: in arcs about `axis` when `polar` (each point an angle in
/// degrees, a radius and a distance along the axis), else straight between the points, or
/// through them in a curve when `smooth`. A `closed` path goes on from its last point to its
/// first.
///
/// # Complexity
/// O(s) for s stations: the degrees a polar path turns over [`ARC_STEP`], or the points of the
/// path (times [`SPAN_STEPS`] when smooth).
pub fn stations(
    path: &[Point],
    polar: bool,
    axis: usize,
    closed: bool,
    smooth: bool,
) -> Vec<Station> {
    if polar {
        polar_stations(path, axis, closed)
    } else if smooth {
        straight_stations(&rounded(path, closed), closed)
    } else {
        straight_stations(path, closed)
    }
}

/// Stations an equal distance apart along the stations of a path, found by the distance
/// walked along their places. With a `spacing` above nothing, as many as fit (one when the path
/// is shorter than the spacing, at most [`MOST_COPIES`]), centred so that the margins at the
/// two ends are equal; on a `closed` path (its last station is its first again) as many as
/// fit once round, the first at the start and none at the seam twice. Otherwise `count` of them from the first end to the last, ends
/// included (one: the middle). Places and directions are interpolated between the stations
/// either side. Empty when there are fewer than two stations to walk along.
///
/// # Complexity
/// O(s + c) for s stations and c copies asked (at most [`MOST_COPIES`]): the distance walked
/// only ever goes forward through the stations.
pub fn spaced(stations: &[Station], spacing: f64, count: usize, closed: bool) -> Vec<Station> {
    let walked: Vec<f64> = stations
        .iter()
        .scan(None::<Point>, |last, &(at, _, _)| {
            let step = last.map_or(0.0, |l| dot(sub(at, l), sub(at, l)).sqrt());
            *last = Some(at);
            Some(step)
        })
        .scan(0.0, |run, step| {
            *run += step;
            Some(*run)
        })
        .collect();
    let length = walked.last().copied().unwrap_or(0.0);
    if stations.len() < 2 {
        return Vec::new();
    }
    let distances: Vec<f64> = if closed {
        // The last station is the first again: the copies go once round, none at the seam twice.
        let n = if spacing > 0.0 {
            ((length / spacing).floor() as usize).clamp(1, MOST_COPIES)
        } else {
            count.clamp(1, MOST_COPIES)
        };
        (0..n).map(|i| length * i as f64 / n as f64).collect()
    } else if spacing > 0.0 {
        let n = (((length / spacing).floor() as usize) + 1).clamp(1, MOST_COPIES);
        let margin = (length - spacing * (n - 1) as f64) / 2.0;
        (0..n).map(|i| margin + spacing * i as f64).collect()
    } else {
        let n = count.clamp(1, MOST_COPIES);
        if n == 1 {
            vec![length / 2.0]
        } else {
            (0..n).map(|i| length * i as f64 / (n - 1) as f64).collect()
        }
    };
    let mut next = 1;
    distances
        .into_iter()
        .filter_map(|d| {
            while next + 1 < walked.len() && walked.get(next).is_some_and(|&w| w < d) {
                next += 1;
            }
            let (a, b) = (stations.get(next - 1)?, stations.get(next)?);
            let (da, db) = (*walked.get(next - 1)?, *walked.get(next)?);
            let t = if db - da > 1e-12 {
                ((d - da) / (db - da)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mix = |p: Point, q: Point| add(scaled(p, 1.0 - t), scaled(q, t));
            Some((mix(a.0, b.0), unit(mix(a.1, b.1)), unit(mix(a.2, b.2))))
        })
        .collect()
}

/// The stations of a polar path: where the outline stands, the direction across it (along
/// the axis) and up from it (away from the axis). The path runs in arcs between its points,
/// a step every [`ARC_STEP`] degrees; a closed one goes on from its last point to its first,
/// onwards in angle.
///
/// # Complexity
/// O(a) for a degrees turned along the whole path.
fn polar_stations(path: &[Point], axis: usize, closed: bool) -> Vec<Station> {
    let (first, second, along) = basis(axis);
    let mut spans: Vec<(Point, Point)> = path
        .iter()
        .copied()
        .zip(path.iter().copied().skip(1))
        .collect();
    if let (true, Some(&start), Some(&end)) = (closed, path.first(), path.last()) {
        let mut angle = start[0];
        while angle <= end[0] {
            angle += 360.0;
        }
        spans.push((end, [angle, start[1], start[2]]));
    }
    let mut dense: Vec<Point> = if closed {
        Vec::new()
    } else {
        path.first().copied().into_iter().collect()
    };
    for (a, b) in spans {
        let steps = (((b[0] - a[0]).abs() / ARC_STEP) as usize).max(2);
        let range = if closed { 0..steps } else { 1..steps + 1 };
        dense.extend(range.map(|i| add(a, scaled(sub(b, a), i as f64 / steps as f64))));
    }
    dense
        .into_iter()
        .map(|[angle, radius, far]| {
            let (s, c) = angle.to_radians().sin_cos();
            let away = add(scaled(first, c), scaled(second, s));
            (add(scaled(away, radius), scaled(along, far)), along, away)
        })
        .collect()
}

/// A curve through `points` (Catmull-Rom), [`SPAN_STEPS`] steps to a span.
///
/// # Complexity
/// O(p) for p points.
pub fn rounded(points: &[Point], closed: bool) -> Vec<Point> {
    let n = points.len();
    if n < 2 {
        return points.to_vec();
    }
    let pick = |i: isize| {
        let i = if closed {
            i.rem_euclid(n as isize)
        } else {
            i.clamp(0, n as isize - 1)
        };
        points.get(i as usize).copied().unwrap_or_default()
    };
    let mut out = Vec::new();
    for i in 0..if closed { n } else { n.saturating_sub(1) } {
        let i = i as isize;
        let (p0, p1, p2, p3) = (pick(i - 1), pick(i), pick(i + 1), pick(i + 2));
        for step in 0..SPAN_STEPS {
            let t = step as f64 / SPAN_STEPS as f64;
            let linear = scaled(sub(p2, p0), t);
            let square = scaled(
                add(
                    sub(add(scaled(p0, 2.0), scaled(p2, 4.0)), scaled(p1, 5.0)),
                    scaled(p3, -1.0),
                ),
                t * t,
            );
            let cube = scaled(
                add(sub(scaled(p1, 3.0), p0), sub(p3, scaled(p2, 3.0))),
                t * t * t,
            );
            out.push(scaled(
                add(add(scaled(p1, 2.0), linear), add(square, cube)),
                0.5,
            ));
        }
    }
    if !closed {
        out.extend(points.last().copied());
    }
    out
}

/// `v` carried round with the turn that takes the direction `from` to the direction `to`
/// (Rodrigues' rotation); `None` when the two are opposite or equal, where no turn is named.
///
/// # Complexity
/// O(1).
fn carried(v: Point, from: Point, to: Point) -> Option<Point> {
    let (c, axis) = (dot(from, to), cross(from, to));
    let s = dot(axis, axis).sqrt();
    if s < 1e-9 {
        return None;
    }
    let k = scaled(axis, 1.0 / s);
    Some(add(
        add(scaled(v, c), scaled(cross(k, v), s)),
        scaled(k, dot(k, v) * (1.0 - c)),
    ))
}

/// The stations of a path of points: the outline starts level (facing x when the path starts
/// straight up) and is carried along, so that it does not twist. A turn that leaves the
/// carried side along the new direction (a right angle) carries it round the turn instead; a
/// point given twice takes the direction of its neighbour.
///
/// # Complexity
/// O(p) for p points.
fn straight_stations(points: &[Point], closed: bool) -> Vec<Station> {
    let n = points.len();
    let at = |i: usize| points.get(i).copied().unwrap_or_default();
    let raw: Vec<Point> = (0..n)
        .map(|i| {
            let before = if closed || i > 0 {
                at((i + n - 1) % n)
            } else {
                at(i)
            };
            let after = if closed || i + 1 < n {
                at((i + 1) % n)
            } else {
                at(i)
            };
            unit(sub(after, before))
        })
        .collect();
    let live = |t: &Point| dot(*t, *t) > 0.5;
    let mut tangents: Vec<Point> = Vec::with_capacity(n);
    let mut last = raw
        .iter()
        .find(|t| live(t))
        .copied()
        .unwrap_or([0.0, 0.0, 1.0]);
    for t in &raw {
        if live(t) {
            last = *t;
        }
        tangents.push(last);
    }
    let mut across: Option<(Point, Point)> = None;
    tangents
        .iter()
        .enumerate()
        .map(|(i, &tangent)| {
            let lift = if tangent[2].abs() < 0.9 {
                [0.0, 0.0, 1.0]
            } else {
                [1.0, 0.0, 0.0]
            };
            let fresh = cross(tangent, lift);
            let seed = across.map_or(fresh, |(side, _)| side);
            let flat = |v: Point| sub(v, scaled(tangent, dot(v, tangent)));
            let mut side = flat(seed);
            if dot(side, side) < 1e-12 {
                let turned = across.and_then(|(s, t)| carried(s, t, tangent));
                side = flat(turned.unwrap_or(fresh));
                if dot(side, side) < 1e-12 {
                    side = flat(fresh);
                }
            }
            let side = unit(side);
            across = Some((side, tangent));
            (at(i), side, cross(side, tangent))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stations_are_an_equal_distance_apart_and_centred_or_fill_the_path() {
        let path = stations(&[[0.0, 0.0, 0.0], [0.0, 0.0, 10.0]], false, 2, false, false);
        let heights =
            |spaced: Vec<Station>| -> Vec<f64> { spaced.iter().map(|s| s.0[2]).collect() };
        let near = |got: Vec<f64>, want: &[f64]| {
            assert_eq!(got.len(), want.len(), "{got:?}");
            assert!(
                got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-9),
                "{got:?}"
            );
        };
        near(heights(spaced(&path, 4.0, 1, false)), &[1.0, 5.0, 9.0]);
        near(heights(spaced(&path, 100.0, 1, false)), &[5.0]);
        near(heights(spaced(&path, 0.0, 3, false)), &[0.0, 5.0, 10.0]);
        near(heights(spaced(&path, 0.0, 1, false)), &[5.0]);
        assert_eq!(spaced(&path, 0.001, 1, false).len(), 200);
        assert!(spaced(&[], 1.0, 1, false).is_empty());
    }
}
