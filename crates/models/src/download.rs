//! Resumable, verified downloads.

use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::manifest::ModelFile;

/// Why a download did not finish.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// The network or server failed; trying again resumes.
    Network(String),
    /// The disk failed.
    Disk(String),
    /// The finished file is not the one promised; it was removed.
    Corrupt,
    /// The caller asked to stop; the partial file is kept.
    Cancelled,
}

/// Fetches `file` into `dir`. `progress` gets the bytes present and returns `false` to stop.
///
/// # Complexity
/// O(n) in the size of the file, including re-reading a partial one.
pub fn fetch(
    file: &ModelFile,
    dir: &Path,
    progress: &mut dyn FnMut(u64) -> bool,
) -> Result<(), Error> {
    let target = dir.join(&file.name);
    if std::fs::metadata(&target).is_ok_and(|m| m.len() == file.size) {
        return Ok(());
    }
    let partial = dir.join(format!("{}.part", file.name));
    let mut hasher = Sha256::new();
    let mut have = hash_existing(&partial, &mut hasher)?;
    if have < file.size {
        have = receive(file, &partial, have, &mut hasher, progress)?;
    }
    if have < file.size {
        return Err(Error::Network(format!("got {have} of {} bytes", file.size)));
    }
    if have != file.size || hex(&hasher.finalize()) != file.sha256 {
        std::fs::remove_file(&partial).map_err(disk)?;
        return Err(Error::Corrupt);
    }
    std::fs::rename(&partial, &target).map_err(disk)
}

/// Bytes read and written at a time.
const CHUNK: usize = 1024 * 1024;

/// Feeds a partial file to the hasher and returns its length.
///
/// # Complexity
/// O(n) in the size of the partial file.
fn hash_existing(partial: &Path, hasher: &mut Sha256) -> Result<u64, Error> {
    let mut file = match File::open(partial) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(disk(error)),
    };
    std::io::copy(&mut file, hasher).map_err(disk)
}

/// Appends the rest of the file to `partial` and returns the length it reached.
///
/// # Complexity
/// O(n) in the bytes received.
fn receive(
    file: &ModelFile,
    partial: &Path,
    mut have: u64,
    hasher: &mut Sha256,
    progress: &mut dyn FnMut(u64) -> bool,
) -> Result<u64, Error> {
    let network = |e: ureq::Error| Error::Network(e.to_string());
    let mut request = ureq::get(&file.url);
    if have > 0 {
        request = request.header("Range", format!("bytes={have}-"));
    }
    let mut response = request.call().map_err(network)?;
    let resumed = response.status() == 206;
    if !resumed {
        // The server sent the whole file: what was kept is of no use.
        have = 0;
        hasher.reset();
    }
    let mut out = File::options()
        .create(true)
        .write(true)
        .append(resumed)
        .truncate(!resumed)
        .open(partial)
        .map_err(disk)?;
    let mut body = response.body_mut().with_config().limit(u64::MAX).reader();
    let mut buffer = vec![0; CHUNK];
    loop {
        let read = match body.read(&mut buffer) {
            Ok(0) => return Ok(have),
            Ok(read) => read,
            Err(error) => return Err(Error::Network(error.to_string())),
        };
        let Some(chunk) = buffer.get(..read) else {
            return Err(Error::Network("impossible read length".to_owned()));
        };
        out.write_all(chunk).map_err(disk)?;
        hasher.update(chunk);
        have += chunk.len() as u64;
        if !progress(have) {
            return Err(Error::Cancelled);
        }
        if have > file.size {
            return Ok(have);
        }
    }
}

/// A disk failure.
///
/// # Complexity
/// O(1).
fn disk(error: std::io::Error) -> Error {
    Error::Disk(error.to_string())
}

/// Lowercase hexadecimal.
///
/// # Complexity
/// O(n) in the number of bytes.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::path::PathBuf;
    use std::sync::mpsc::{Receiver, channel};

    use super::*;

    /// A request that never arrives must fail the test, not hang it.
    const WAIT: std::time::Duration = std::time::Duration::from_secs(5);

    /// SHA-256 of `abcdefgh`.
    const HASH: &str = "9c56cc51b374c3ba189210d5b6d4bf57790d351c96c47c02190ecf1e430635ab";

    /// Serves one request and reports the `Range` it asked for.
    fn serve(status: &'static str, body: &'static str) -> (ModelFile, Receiver<Option<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/f", listener.local_addr().unwrap());
        let (send, receive) = channel();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut range = None;
            for line in BufReader::new(stream.try_clone().unwrap()).lines() {
                let line = line.unwrap();
                if line.is_empty() {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("range:") {
                    range = Some(value.trim().to_owned());
                }
            }
            send.send(range).unwrap();
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(head.as_bytes()).unwrap();
        });
        let file = ModelFile {
            name: "f".into(),
            url,
            size: 8,
            sha256: HASH.into(),
        };
        (file, receive)
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sanggar-dl-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn keep_going(_: u64) -> bool {
        true
    }

    #[test]
    fn downloads_and_verifies() {
        let dir = folder("whole");
        let (file, asked) = serve("200 OK", "abcdefgh");
        let mut last = 0;
        fetch(&file, &dir, &mut |bytes| {
            last = bytes;
            true
        })
        .unwrap();
        assert_eq!(last, 8);
        assert_eq!(asked.recv_timeout(WAIT).unwrap(), None);
        assert_eq!(std::fs::read(dir.join("f")).unwrap(), b"abcdefgh");
        assert!(!dir.join("f.part").exists());
    }

    #[test]
    fn resumes_from_the_partial_file() {
        let dir = folder("resume");
        std::fs::write(dir.join("f.part"), b"abc").unwrap();
        let (file, asked) = serve("206 Partial Content", "defgh");
        fetch(&file, &dir, &mut keep_going).unwrap();
        assert_eq!(
            asked.recv_timeout(WAIT).unwrap().as_deref(),
            Some("bytes=3-")
        );
        assert_eq!(std::fs::read(dir.join("f")).unwrap(), b"abcdefgh");
    }

    #[test]
    fn starts_over_when_the_server_ignores_the_range() {
        let dir = folder("norange");
        std::fs::write(dir.join("f.part"), b"zzz").unwrap();
        let (file, _asked) = serve("200 OK", "abcdefgh");
        fetch(&file, &dir, &mut keep_going).unwrap();
        assert_eq!(std::fs::read(dir.join("f")).unwrap(), b"abcdefgh");
    }

    #[test]
    fn removes_a_file_with_the_wrong_content() {
        let dir = folder("corrupt");
        let (file, _asked) = serve("200 OK", "abcdefgX");
        assert_eq!(fetch(&file, &dir, &mut keep_going), Err(Error::Corrupt));
        assert!(!dir.join("f").exists() && !dir.join("f.part").exists());
    }

    #[test]
    fn a_short_answer_keeps_the_partial_file() {
        let dir = folder("short");
        let (file, _asked) = serve("200 OK", "abc");
        assert!(matches!(
            fetch(&file, &dir, &mut keep_going),
            Err(Error::Network(_))
        ));
        assert_eq!(std::fs::read(dir.join("f.part")).unwrap(), b"abc");
    }

    #[test]
    fn stops_when_asked() {
        let dir = folder("stop");
        let (file, _asked) = serve("200 OK", "abcdefgh");
        assert_eq!(fetch(&file, &dir, &mut |_| false), Err(Error::Cancelled));
        assert!(!dir.join("f").exists());
    }

    #[test]
    fn does_not_ask_again_for_a_complete_file() {
        let dir = folder("done");
        std::fs::write(dir.join("f"), b"abcdefgh").unwrap();
        let file = ModelFile {
            name: "f".into(),
            url: "http://127.0.0.1:1/f".into(),
            size: 8,
            sha256: HASH.into(),
        };
        fetch(&file, &dir, &mut keep_going).unwrap();
    }
}
