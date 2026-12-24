//! Flat outlines: the section a swept part is drawn with, as a list of points across and up.
//! Here is what is asked of one before it is made into a solid: its area, and its cut into
//! triangles for the two ends of the part.

/// The twice-the-area test is exact for the corners seen here; this is how near to nothing
/// an area or a turn is taken to be none.
const NEARLY_NOTHING: f64 = 1e-9;

/// The signed area of an outline: positive when it runs anticlockwise.
///
/// # Complexity
/// O(n) for n points.
pub fn area(points: &[[f64; 2]]) -> f64 {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
        .sum::<f64>()
        / 2.0
}

/// Which side of the line from `a` to `b` the point `p` lies on: positive on the left.
///
/// # Complexity
/// O(1).
fn side(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

/// Whether the segments `a`-`b` and `c`-`d` cross or touch.
///
/// # Complexity
/// O(1).
fn meet(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let (s1, s2) = (side(a, b, c), side(a, b, d));
    let (s3, s4) = (side(c, d, a), side(c, d, b));
    if s1 * s2 < 0.0 && s3 * s4 < 0.0 {
        return true;
    }
    let on = |p: [f64; 2], q: [f64; 2], r: [f64; 2], s: f64| {
        s.abs() < NEARLY_NOTHING
            && r[0] >= p[0].min(q[0]) - NEARLY_NOTHING
            && r[0] <= p[0].max(q[0]) + NEARLY_NOTHING
            && r[1] >= p[1].min(q[1]) - NEARLY_NOTHING
            && r[1] <= p[1].max(q[1]) + NEARLY_NOTHING
    };
    on(a, b, c, s1) || on(a, b, d, s2) || on(c, d, a, s3) || on(c, d, b, s4)
}

/// Whether the outline crosses or touches itself: two edges that do not share a corner
/// meet.
///
/// # Complexity
/// O(n^2) for n points: every edge against every other. n is at most 64 (`MOST_POINTS`), and
/// no dependency is added for a sweep line.
fn crosses(points: &[[f64; 2]]) -> bool {
    let n = points.len();
    let at = |i: usize| points.get(i % n).copied().unwrap_or_default();
    (0..n).any(|i| {
        (i + 2..n)
            .filter(|&j| !(i == 0 && j == n - 1))
            .any(|j| meet(at(i), at(i + 1), at(j), at(j + 1)))
    })
}

/// The outline cut into `n - 2` triangles of indices into `points`, each turning the same way
/// as the outline does. `None` for fewer than 3 points, an outline with no area, or one that
/// crosses itself. Ear clipping.
///
/// # Complexity
/// O(n^3) for n points: each of the n ears is looked for among the n corners that are left, each
/// checked against the n corners for one inside it, and removing it from the list is O(n).
/// n is at most 64, so no better method is worth a dependency.
pub fn triangulated(points: &[[f64; 2]]) -> Option<Vec<[usize; 3]>> {
    let whole = area(points);
    if points.len() < 3 || whole.abs() < NEARLY_NOTHING || crosses(points) {
        return None;
    }
    let turn = whole.signum();
    let at = |i: usize| points.get(i).copied().unwrap_or_default();
    let mut left: Vec<usize> = (0..points.len()).collect();
    let mut cut = Vec::with_capacity(points.len() - 2);
    while left.len() > 3 {
        let n = left.len();
        let ear = (0..n).find(|&i| {
            let ids = [
                left.get((i + n - 1) % n),
                left.get(i),
                left.get((i + 1) % n),
            ];
            let [Some(&a), Some(&b), Some(&c)] = ids else {
                return false;
            };
            let corner = side(at(a), at(b), at(c)) * turn;
            corner > NEARLY_NOTHING
                && !left.iter().any(|&p| {
                    ![a, b, c].contains(&p) && {
                        let q = at(p);
                        side(at(a), at(b), q) * turn >= -NEARLY_NOTHING
                            && side(at(b), at(c), q) * turn >= -NEARLY_NOTHING
                            && side(at(c), at(a), q) * turn >= -NEARLY_NOTHING
                    }
                })
        })?;
        let ids = [(ear + n - 1) % n, ear, (ear + 1) % n].map(|i| left.get(i).copied());
        if let [Some(a), Some(b), Some(c)] = ids {
            cut.push([a, b, c]);
        }
        left.remove(ear);
    }
    if let [a, b, c] = left[..] {
        cut.push([a, b, c]);
    }
    Some(cut)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outline_with_a_notch_is_cut_into_triangles_that_stay_inside() {
        let l = [
            [0.0, 0.0],
            [4.0, 0.0],
            [4.0, 1.0],
            [1.0, 1.0],
            [1.0, 3.0],
            [0.0, 3.0],
        ];
        assert!((area(&l) - 6.0).abs() < 1e-12);
        let cut = triangulated(&l).unwrap_or_default();
        assert_eq!(cut.len(), 4);
        let each: Vec<f64> = cut
            .iter()
            .map(|t| area(&t.map(|i| l.get(i).copied().unwrap_or_default())))
            .collect();
        assert!(
            each.iter().all(|a| *a > 0.0),
            "a fan from the first corner would turn one over: {each:?}"
        );
        assert!((each.iter().sum::<f64>() - 6.0).abs() < 1e-9);
        let mut clockwise = l;
        clockwise.reverse();
        assert!(area(&clockwise) < 0.0);
        assert!(triangulated(&clockwise).is_some_and(|c| c.len() == 4));
    }

    #[test]
    fn an_outline_that_cannot_be_a_surface_is_refused() {
        let bow_tie = [[0.0, 0.0], [2.0, 2.0], [2.0, 0.0], [0.0, 2.0]];
        assert_eq!(triangulated(&bow_tie), None, "a bow tie crosses itself");
        assert_eq!(triangulated(&[[0.0, 0.0], [1.0, 0.0]]), None);
        let flat = [[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]];
        assert_eq!(triangulated(&flat), None, "no area");
    }
}
