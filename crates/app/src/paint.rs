//! Turning SVG into pixels with the fonts of this machine.

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{FontdbResolver, Options, Resolvers, Tree};
use sanggar_core::explain::FONTS;

/// The drawing read with the fonts of this machine, which are looked up once per run.
///
/// # Complexity
/// O(s) in the size of the SVG, after O(F) once for F installed fonts.
fn read(svg: &str) -> Result<Tree, String> {
    static INSTALLED: LazyLock<FontdbResolver> = LazyLock::new(FontdbResolver::system);
    let with = Resolvers {
        font: &*INSTALLED,
        ..Resolvers::default()
    };
    Tree::from_str(svg, &Options::default(), &with).map_err(|e| e.to_string())
}

/// The drawing painted `size` large.
///
/// # Complexity
/// O(s + p) for an SVG of s bytes and p pixels.
fn painted(svg: &str, (width, height): (u32, u32)) -> Result<Pixmap, String> {
    let tree = read(svg)?;
    let mut pixmap = Pixmap::new(width, height).ok_or("a frame of no size")?;
    let drawn = tree.size();
    let scale = Transform::from_scale(width as f32 / drawn.width(), height as f32 / drawn.height());
    resvg::render(&tree, scale, &mut pixmap.as_mut());
    Ok(pixmap)
}

/// Pixels of an SVG scaled to `size`, as RGBA.
///
/// # Complexity
/// O(s + p) for an SVG of s bytes and p pixels.
pub fn pixels(svg: &str, size: (u32, u32)) -> Result<Vec<u8>, String> {
    painted(svg, size).map(Pixmap::take)
}

/// The same as a PNG.
///
/// # Complexity
/// O(s + p).
pub fn png(svg: &str, size: (u32, u32)) -> Result<Vec<u8>, String> {
    painted(svg, size)?.encode_png().map_err(|e| e.to_string())
}

/// How far down the frame a caption's baseline sits. Low enough to read as a caption, high
/// enough to stay off the bottom fifth, where the subject of a vertical shot usually stands.
pub const CAPTION_LINE: f64 = 0.68;

/// A transparent PNG of `words` as a short film's caption, yellow with a black edge, low on
/// a frame of `size`.
///
/// # Complexity
/// O(n + p) for n characters and p pixels.
pub fn caption(words: &str, size: (u32, u32)) -> Result<Vec<u8>, String> {
    let (w, h) = (
        540.0_f64,
        540.0 * f64::from(size.1) / f64::from(size.0.max(1)),
    );
    let safe: String = words
        .chars()
        .map(|c| match c {
            '&' => "&amp;".to_owned(),
            '<' => "&lt;".to_owned(),
            '>' => "&gt;".to_owned(),
            c if c.is_control() => " ".to_owned(),
            c => c.to_string(),
        })
        .collect();
    let mut ruler = Ruler::default();
    let mut font = 64.0_f64;
    while font > 24.0 && ruler.width(&safe, font) > w * 0.88 {
        font -= 4.0;
    }
    let y = h * CAPTION_LINE;
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}"><text x="{x}" y="{y}" text-anchor="middle" font-family="{FONTS}" font-weight="bold" font-size="{font}" fill="#EEC10C" stroke="#111111" stroke-width="{edge}" paint-order="stroke" stroke-linejoin="round">{safe}</text></svg>"##,
        x = w / 2.0,
        edge = font / 6.0,
    );
    png(&svg, size)
}

/// The drawing laid over the PNG `under`, which must be `size` large.
///
/// # Complexity
/// O(s + p).
fn laid(svg: &str, under: &Path, size: (u32, u32)) -> Result<Pixmap, String> {
    let mut picture = Pixmap::load_png(under).map_err(|e| e.to_string())?;
    if (picture.width(), picture.height()) != size {
        return Err("the rendered picture has the wrong size".to_owned());
    }
    let tree = read(svg)?;
    let drawn = tree.size();
    let scale = Transform::from_scale(
        size.0 as f32 / drawn.width(),
        size.1 as f32 / drawn.height(),
    );
    resvg::render(&tree, scale, &mut picture.as_mut());
    Ok(picture)
}

/// Pixels, as RGBA, of the drawing over a rendered picture.
///
/// # Complexity
/// O(s + p).
pub fn over(svg: &str, under: &Path, size: (u32, u32)) -> Result<Vec<u8>, String> {
    laid(svg, under, size).map(Pixmap::take)
}

/// The same as a PNG.
///
/// # Complexity
/// O(s + p).
pub fn over_png(svg: &str, under: &Path, size: (u32, u32)) -> Result<Vec<u8>, String> {
    laid(svg, under, size)?
        .encode_png()
        .map_err(|e| e.to_string())
}

/// How wide words are at a size; each is measured once.
#[derive(Default)]
pub struct Ruler(HashMap<(String, u64), f64>);

impl Ruler {
    /// The width of `text` at `size`.
    ///
    /// # Complexity
    /// O(n) in its length the first time, then O(n) to find it again.
    pub fn width(&mut self, text: &str, size: f64) -> f64 {
        *self
            .0
            .entry((text.to_owned(), size.to_bits()))
            .or_insert_with(|| measure(text, size))
    }
}

/// The width the words take when drawn; a guess if they cannot be drawn.
///
/// # Complexity
/// O(n) in their length.
fn measure(text: &str, size: f64) -> f64 {
    let safe: String = text
        .chars()
        .map(|c| match c {
            '&' => "&amp;".to_owned(),
            '<' => "&lt;".to_owned(),
            '>' => "&gt;".to_owned(),
            c if c.is_control() => " ".to_owned(),
            c => c.to_string(),
        })
        .collect();
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><text y="{size}" font-family="{FONTS}" font-weight="bold" font-size="{size}">{safe}</text></svg>"#
    );
    let drawn = read(&svg)
        .ok()
        .and_then(|tree| tree.root().abs_bounding_box())
        .map(|around| f64::from(around.width()));
    drawn
        .filter(|width| *width > 0.0)
        .unwrap_or(text.chars().count() as f64 * size * 0.55)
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

    #[test]
    fn captions_stay_off_the_bottom_fifth_where_the_subject_stands() {
        assert!((0.55..=0.75).contains(&CAPTION_LINE), "{CAPTION_LINE}");
    }
}
