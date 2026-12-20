//! Flat outlines: the section a swept part is drawn with, as a list of points across and up.
//! Here is what is asked of one before it is made into a solid: its area, and its cut into
//! triangles for the two ends of the part.

/// The signed area of an outline. Not measured yet.
///
/// # Complexity
/// O(1).
pub fn area(_points: &[[f64; 2]]) -> f64 {
    0.0
}

/// The outline cut into triangles. Not cut yet.
///
/// # Complexity
/// O(1).
pub fn triangulated(_points: &[[f64; 2]]) -> Option<Vec<[usize; 3]>> {
    None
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
