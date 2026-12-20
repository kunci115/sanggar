//! Paths and the places along them. A path of points gives stations, each with the direction
//! across it and the direction up from it; copies of a part are then set at points an equal
//! distance apart. Nothing here builds a surface.

/// A place or a direction: x, y, z.
pub type Point = [f64; 3];

/// Where something stands on a path, the direction across the path, and the direction up from
/// it (away from the axis of a polar path).
pub type Station = (Point, Point, Point);

/// The stations of a path. Not made yet.
///
/// # Complexity
/// O(1).
pub fn stations(
    _path: &[Point],
    _polar: bool,
    _axis: usize,
    _closed: bool,
    _smooth: bool,
) -> Vec<Station> {
    Vec::new()
}

/// Stations an equal distance apart along the stations of a path. Not made yet.
///
/// # Complexity
/// O(1).
pub fn spaced(_stations: &[Station], _spacing: f64, _count: usize) -> Vec<Station> {
    Vec::new()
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
        near(heights(spaced(&path, 4.0, 1)), &[1.0, 5.0, 9.0]);
        near(heights(spaced(&path, 100.0, 1)), &[5.0]);
        near(heights(spaced(&path, 0.0, 3)), &[0.0, 5.0, 10.0]);
        near(heights(spaced(&path, 0.0, 1)), &[5.0]);
        assert_eq!(spaced(&path, 0.001, 1).len(), 200);
        assert!(spaced(&[], 1.0, 1).is_empty());
    }
}
