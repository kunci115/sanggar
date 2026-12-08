//! PNG in and out, always as 8-bit RGBA.

/// A decoded picture: width, height, RGBA rows from the top.
#[derive(Debug, PartialEq, Eq)]
pub struct Rgba {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Four bytes a pixel.
    pub data: Vec<u8>,
}

/// Larger pictures are refused: a few bytes of PNG can claim gigabytes.
pub const MOST_PIXELS: u64 = 48_000_000;

/// Reads a PNG of any colour type.
///
/// # Complexity
/// O(p) for p pixels.
pub fn decode(png: &[u8]) -> Result<Rgba, String> {
    let bad = |e: png::DecodingError| format!("not a readable PNG: {e}");
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let info = decoder.read_header_info().map_err(bad)?;
    let (width, height) = (info.width, info.height);
    if u64::from(width) * u64::from(height) > MOST_PIXELS {
        return Err("the picture is too large".into());
    }
    let mut reader = decoder.read_info().map_err(bad)?;
    let size = reader
        .output_buffer_size()
        .ok_or("the picture is too large")?;
    let mut raw = vec![0; size];
    let frame = reader.next_frame(&mut raw).map_err(bad)?;
    raw.truncate(frame.buffer_size());
    let data = match frame.color_type {
        png::ColorType::Rgba => raw,
        png::ColorType::Rgb => raw
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[r, g, b]| [r, g, b, 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => raw
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|&[v, a]| [v, v, v, a])
            .collect(),
        png::ColorType::Grayscale => raw.iter().flat_map(|&v| [v, v, v, 255]).collect(),
        png::ColorType::Indexed => return Err("the palette could not be expanded".into()),
    };
    Ok(Rgba {
        width,
        height,
        data,
    })
}

/// Writes RGBA rows as a PNG.
///
/// # Complexity
/// O(p) for p pixels.
pub fn encode(width: u32, height: u32, data: &[u8]) -> Result<Vec<u8>, String> {
    if (width as usize) * (height as usize) * 4 != data.len() {
        return Err("the bytes do not fit the size".into());
    }
    let bad = |e: png::EncodingError| format!("cannot write the PNG: {e}");
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(bad)?;
    writer.write_image_data(data).map_err(bad)?;
    writer.finish().map_err(bad)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_reads_back() {
        let data: Vec<u8> = (0..5 * 3 * 4).map(|i| (i * 11 % 256) as u8).collect();
        let read = decode(&encode(5, 3, &data).unwrap()).unwrap();
        assert_eq!(
            read,
            Rgba {
                width: 5,
                height: 3,
                data
            }
        );
    }

    #[test]
    fn colour_without_alpha_and_grey_become_rgba() {
        for (colour, bytes, expected) in [
            (png::ColorType::Rgb, vec![1, 2, 3], [1, 2, 3, 255]),
            (png::ColorType::Grayscale, vec![9], [9, 9, 9, 255]),
            (png::ColorType::GrayscaleAlpha, vec![9, 7], [9, 9, 9, 7]),
        ] {
            let mut out = Vec::new();
            let mut encoder = png::Encoder::new(&mut out, 1, 1);
            encoder.set_color(colour);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&bytes)
                .unwrap();
            assert_eq!(decode(&out).unwrap().data, expected, "{colour:?}");
        }
    }

    #[test]
    fn refuses_rubbish_wrong_sizes_and_giants() {
        assert!(decode(b"not a png").is_err());
        assert!(encode(2, 2, &[0; 15]).is_err());
        let mut out = Vec::new();
        let encoder = png::Encoder::new(&mut out, 20_000, 20_000);
        drop(encoder.write_header().unwrap());
        assert!(decode(&out).unwrap_err().contains("large"));
    }
}
