//! Turning SVG into pixels with the fonts of this machine.

/// Pixels of an SVG scaled to `size`, as RGBA.
///
/// # Complexity
/// O(s + p) for an SVG of s bytes and p pixels.
pub fn pixels(_svg: &str, _size: (u32, u32)) -> Result<Vec<u8>, String> {
    Err("not yet".to_owned())
}

/// The same as a PNG.
///
/// # Complexity
/// O(s + p).
pub fn png(_svg: &str, _size: (u32, u32)) -> Result<Vec<u8>, String> {
    Err("not yet".to_owned())
}

/// How wide words are at a size; each is measured once.
#[derive(Default)]
pub struct Ruler(());

impl Ruler {
    /// The width of `text` at `size`.
    ///
    /// # Complexity
    /// O(n) in its length the first time, then O(n) to find it again.
    pub fn width(&mut self, _text: &str, _size: f64) -> f64 {
        0.0
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    const RED: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><rect width="4" height="4" fill="#ff0000"/></svg>"##;

    #[test]
    fn a_drawing_becomes_pixels_of_the_asked_size() {
        let rgba = pixels(RED, (8, 6)).unwrap();
        assert_eq!(rgba.len(), 8 * 6 * 4);
        assert_eq!(rgba.get(..4), Some([255, 0, 0, 255].as_slice()));
        let picture = png(RED, (8, 6)).unwrap();
        assert!(picture.starts_with(b"\x89PNG"));
    }

    #[test]
    fn longer_and_larger_words_are_wider() {
        let mut ruler = Ruler::default();
        let short = ruler.width("ab", 40.0);
        assert!(short > 10.0);
        assert!(ruler.width("abababab", 40.0) > short * 3.0);
        assert!(ruler.width("ab", 80.0) > short * 1.8);
        assert!((ruler.width("ab", 40.0) - short).abs() < f64::EPSILON);
    }
}
