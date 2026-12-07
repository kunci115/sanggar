//! The settings of an image travel inside its PNG, in a `tEXt` chunk.

use sanggar_core::job::Request;

/// A copy of `png` that remembers `request`.
///
/// # Complexity
/// O(n) in the size of the image.
pub fn embed(_png: &[u8], _request: &Request) -> Result<Vec<u8>, String> {
    Ok(Vec::new())
}

/// The settings stored in `png`, if Sanggar wrote any.
///
/// # Complexity
/// O(n) in the size of the image.
pub fn read(_png: &[u8]) -> Option<Request> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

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
}
