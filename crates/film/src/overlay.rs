//! The title bar and the one-sentence subtitles, drawn as SVG and painted with the fonts of
//! this machine.

use std::sync::LazyLock;

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{FontdbResolver, Options, Resolvers, Tree};

/// Frame width in pixels.
pub const WIDTH: u32 = 540;
/// Frame height in pixels.
pub const HEIGHT: u32 = 960;

/// Escapes text for use inside SVG.
///
/// # Complexity
/// O(n) in the text.
fn esc(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Greedy line breaks of at most `width` characters.
///
/// # Complexity
/// O(n) in the text.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

/// The title bar: up to three centred lines (kicker, title, line) on a dark band.
///
/// # Complexity
/// O(n) in the text.
pub fn title_svg(lines: &[String]) -> String {
    let mut svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='{WIDTH}' height='{HEIGHT}'><rect width='{WIDTH}' height='150' fill='#0e1834' fill-opacity='0.92'/>"
    );
    let rows = [
        (6.0, 42.0, "#ffd23f"),
        (50.0, 42.0, "#ffffff"),
        (108.0, 22.0, "#9fd3ff"),
    ];
    for (line, (top, size, colour)) in lines.iter().zip(rows) {
        svg.push_str(&format!(
            "<text x='{}' y='{}' font-family='Arial Black, Arial' font-weight='900' font-size='{size}' fill='{colour}' text-anchor='middle'>{}</text>",
            WIDTH / 2,
            top + size * 0.905,
            esc(line)
        ));
    }
    svg.push_str("</svg>");
    svg
}

/// A subtitle: white text with a black edge on a translucent rounded box near the bottom.
///
/// # Complexity
/// O(n) in the text.
pub fn subtitle_svg(text: &str) -> String {
    let lines = wrap(text, 24);
    let box_height = lines.len() as f64 * 46.0 + 18.0;
    let top = f64::from(HEIGHT) - 90.0 - box_height;
    let mut svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='{WIDTH}' height='{HEIGHT}'><rect x='20' y='{top}' width='{}' height='{box_height}' rx='14' fill='#000' fill-opacity='0.59'/>",
        WIDTH - 40
    );
    for (k, line) in lines.iter().enumerate() {
        svg.push_str(&format!(
            "<text x='{}' y='{}' font-family='Arial, Helvetica' font-weight='700' font-size='36' fill='#fff' stroke='#000' stroke-width='4' paint-order='stroke' text-anchor='middle'>{}</text>",
            WIDTH / 2,
            top + 9.0 + k as f64 * 46.0 + 36.0 * 0.905,
            esc(line)
        ));
    }
    svg.push_str("</svg>");
    svg
}

/// Paints an SVG into a PNG the size of a frame.
///
/// # Complexity
/// O(s + p) for an SVG of s bytes and p pixels, after one scan of the installed fonts.
pub fn png(svg: &str) -> Result<Vec<u8>, String> {
    static FONTS: LazyLock<FontdbResolver> = LazyLock::new(FontdbResolver::system);
    let resolvers = Resolvers {
        font: &*FONTS,
        ..Resolvers::default()
    };
    let tree = Tree::from_str(svg, &Options::default(), &resolvers).map_err(|e| e.to_string())?;
    let mut pixmap = Pixmap::new(WIDTH, HEIGHT).ok_or("a frame of no size")?;
    resvg::render(&tree, Transform::identity(), &mut pixmap.as_mut());
    pixmap.encode_png().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapping_never_passes_the_width_and_keeps_the_words() {
        let lines = wrap("Kereta ini masih rencana besar", 24);
        assert!(lines.iter().all(|l| l.chars().count() <= 24));
        assert_eq!(lines.join(" "), "Kereta ini masih rencana besar");
        assert_eq!(wrap("", 24), Vec::<String>::new());
    }

    #[test]
    fn markup_in_a_subtitle_cannot_break_the_picture() {
        let svg = subtitle_svg("A & B <i>");
        assert!(svg.contains("A &amp; B &lt;i&gt;"));
        assert!(png(&svg).is_ok());
    }

    #[test]
    fn the_title_bar_paints_only_the_top_band() {
        let bytes = png(&title_svg(&[
            "SERI".into(),
            "RENCANA".into(),
            "Bekasi".into(),
        ]))
        .unwrap();
        let img = image::load_from_memory(&bytes).unwrap().to_rgba8();
        assert_eq!((img.width(), img.height()), (WIDTH, HEIGHT));
        assert!(img.get_pixel(2, 140).0[3] > 200);
        assert_eq!(img.get_pixel(2, 400).0[3], 0);
    }
}
