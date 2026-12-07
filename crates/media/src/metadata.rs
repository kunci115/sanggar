//! The settings of an image travel inside its PNG, in a `tEXt` chunk.

use sanggar_core::job::{Lora, Request};
use serde_json::{Value, json};

/// The eight bytes every PNG starts with.
const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Keyword of the text chunk, with its terminating zero.
const KEYWORD: &[u8] = b"sanggar\0";

/// A copy of `png` that remembers `request`.
///
/// # Complexity
/// O(n) in the size of the image.
pub fn embed(png: &[u8], request: &Request) -> Result<Vec<u8>, String> {
    // The header chunk comes first and the new chunk goes right after it.
    let header = match chunks(png).next() {
        Some((kind, data)) if kind == b"IHDR" => SIGNATURE.len() + 12 + data.len(),
        _ => return Err("not a PNG".to_owned()),
    };
    let (head, tail) = png
        .split_at_checked(header)
        .ok_or_else(|| "not a PNG".to_owned())?;
    let settings = json!({
        "prompt": request.prompt,
        "width": request.width,
        "height": request.height,
        "steps": request.steps,
        "seed": request.seed,
        "loras": request.loras.iter().map(|l| json!([l.name, l.weight])).collect::<Vec<_>>(),
    });
    let data = [KEYWORD, ascii(&settings.to_string()).as_bytes()].concat();
    let length = u32::try_from(data.len()).map_err(|_| "settings too long".to_owned())?;
    let mut crc = crc32fast::Hasher::new();
    crc.update(b"tEXt");
    crc.update(&data);
    Ok([
        head,
        &length.to_be_bytes(),
        b"tEXt",
        &data,
        &crc.finalize().to_be_bytes(),
        tail,
    ]
    .concat())
}

/// The settings stored in `png`, if Sanggar wrote any.
///
/// # Complexity
/// O(n) in the size of the image.
pub fn read(png: &[u8]) -> Option<Request> {
    let text = chunks(png)
        .filter(|(kind, _)| *kind == b"tEXt")
        .find_map(|(_, data)| data.strip_prefix(KEYWORD))?;
    let value: Value = serde_json::from_slice(text).ok()?;
    let number = |key: &str| u32::try_from(value.get(key)?.as_u64()?).ok();
    Some(Request {
        prompt: value.get("prompt")?.as_str()?.to_owned(),
        width: number("width")?,
        height: number("height")?,
        steps: number("steps")?,
        seed: value.get("seed")?.as_i64()?,
        init: None,
        loras: value
            .get("loras")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|pair| {
                Some(Lora {
                    name: pair.get(0)?.as_str()?.to_owned(),
                    weight: i16::try_from(pair.get(1)?.as_i64()?).ok()?,
                })
            })
            .collect(),
        frames: 1,
    })
}

/// The chunks of a PNG as (type, data), ending at the first malformed one.
///
/// # Complexity
/// O(c) to walk c chunks.
fn chunks(png: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut rest = png.strip_prefix(SIGNATURE).unwrap_or_default();
    std::iter::from_fn(move || {
        let (length, after) = rest.split_first_chunk::<4>()?;
        let (kind, after) = after.split_at_checked(4)?;
        let length = usize::try_from(u32::from_be_bytes(*length)).ok()?;
        let (data, after) = after.split_at_checked(length)?;
        rest = after.get(4..)?;
        Some((kind, data))
    })
}

/// Rewrites JSON so that it only holds ASCII, which `tEXt` can carry safely.
///
/// # Complexity
/// O(n) in the length of the text.
fn ascii(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    let mut units = [0; 2];
    for character in json.chars() {
        if character.is_ascii() {
            out.push(character);
        } else {
            for unit in character.encode_utf16(&mut units) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = u32::try_from(data.len()).unwrap().to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let mut crc = crc32fast::Hasher::new();
        crc.update(kind);
        crc.update(data);
        out.extend_from_slice(&crc.finalize().to_be_bytes());
        out
    }

    fn png() -> Vec<u8> {
        [
            SIGNATURE,
            &chunk(b"IHDR", &[0; 13]),
            &chunk(b"IDAT", b"pixels"),
            &chunk(b"IEND", b""),
        ]
        .concat()
    }

    fn request() -> Request {
        Request {
            prompt: "kopi \"pagi\" — émoji ☕\nbaris dua".into(),
            width: 1024,
            height: 512,
            steps: 8,
            seed: -9,
            init: None,
            loras: Vec::new(),
            frames: 1,
        }
    }

    #[test]
    fn what_goes_in_comes_out() {
        let stored = embed(&png(), &request()).unwrap();
        let back = read(&stored).unwrap();
        let asked = request();
        assert_eq!(back.prompt, asked.prompt);
        assert_eq!(
            (back.width, back.height, back.steps, back.seed),
            (asked.width, asked.height, asked.steps, asked.seed)
        );
    }

    /// Only a chunk is added, after the header, so every viewer still opens the file.
    #[test]
    fn leaves_the_image_chunks_alone() {
        let original = png();
        let stored = embed(&original, &request()).unwrap();
        let header = SIGNATURE.len() + chunk(b"IHDR", &[0; 13]).len();
        assert_eq!(stored[..header], original[..header]);
        assert_eq!(&stored[header + 4..header + 8], b"tEXt");
        assert!(stored.ends_with(&original[header..]));
        // Latin-1 only inside tEXt: the text is escaped to ASCII.
        let added = &stored[header..stored.len() - (original.len() - header)];
        assert!(added[8..added.len() - 4].is_ascii());
    }

    #[test]
    fn refuses_what_is_not_a_png() {
        assert!(embed(b"jpeg", &request()).is_err());
        assert_eq!(read(b"jpeg").map(|r| r.prompt), None);
        assert_eq!(read(&png()).map(|r| r.prompt), None);
    }

    #[test]
    fn survives_a_truncated_file() {
        let stored = embed(&png(), &request()).unwrap();
        for length in 0..stored.len() {
            let _ = read(&stored[..length]);
        }
    }

    #[test]
    fn remembers_adapters() {
        let mut asked = request();
        asked.loras = vec![sanggar_core::job::Lora {
            name: "s.safetensors".into(),
            weight: 75,
        }];
        let back = read(&embed(&png(), &asked).unwrap()).unwrap();
        assert_eq!(back.loras, asked.loras);
    }
}
