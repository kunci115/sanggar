//! The keys of the services a film may call (Sketchfab, Mapillary, ElevenLabs). A key is read
//! from the environment first and then from `cloud.env` in the studio's folder, the file the
//! README tells a person to put it in, so a studio started without that file loaded into its
//! environment still finds it. A key is never printed and never put in an address.

use std::path::Path;

/// The value of the first of `names` that `text` (the lines of a `cloud.env`) sets to
/// something: a line reads `NAME=value`, with or without `export` before it and quotes
/// around the value. Lines that start with `#` are notes.
///
/// # Complexity
/// O(n · l) for n names and l lines.
pub fn secret_in(text: &str, names: &[&str]) -> Option<String> {
    names.iter().find_map(|name| {
        text.lines().find_map(|line| {
            let line = line.trim();
            let line = line.strip_prefix("export ").unwrap_or(line).trim_start();
            let value = line.strip_prefix(name)?.trim_start().strip_prefix('=')?;
            let value = value.trim().trim_matches(['"', '\'']).trim();
            (!value.is_empty()).then(|| value.to_owned())
        })
    })
}

/// The key known under one of `names`: the environment first, then `cloud.env` in `home`.
///
/// # Complexity
/// O(n · l) for n names and l lines of the file.
pub fn secret_at(home: &Path, names: &[&str]) -> Option<String> {
    names
        .iter()
        .find_map(|name| {
            std::env::var(name)
                .ok()
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        })
        .or_else(|| {
            let text = std::fs::read_to_string(home.join("cloud.env")).ok()?;
            secret_in(&text, names)
        })
}

/// The key known under one of `names`, looked for in the studio folder `SANGGAR_HOME` names.
///
/// # Complexity
/// O(n · l) for n names and l lines of the file.
pub fn secret(names: &[&str]) -> Option<String> {
    let home = std::env::var("SANGGAR_HOME").unwrap_or_default();
    secret_at(Path::new(&home), names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_read_from_the_lines_of_cloud_env() {
        let text =
            "# a note with NAME=inside\nOTHER=1\nexport sketchfab_key = \"abc 123\" \nEMPTY=\n";
        assert_eq!(
            secret_in(text, &["SKETCHFAB_TOKEN", "sketchfab_key"]),
            Some("abc 123".to_owned())
        );
        assert_eq!(secret_in(text, &["OTHER"]), Some("1".to_owned()));
        assert_eq!(secret_in(text, &["EMPTY"]), None);
        assert_eq!(secret_in(text, &["NAME"]), None);
        assert_eq!(secret_in(text, &["OTHER_LONGER"]), None);
    }

    #[test]
    fn a_studio_without_the_key_in_its_environment_still_finds_it_in_its_folder() {
        let home = std::env::temp_dir().join(format!("sanggar_keys_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&home);
        let _ = std::fs::write(
            home.join("cloud.env"),
            "sanggar_test_only_key=from-the-file\n",
        );
        assert_eq!(
            secret_at(&home, &["SANGGAR_TEST_ONLY_KEY", "sanggar_test_only_key"]),
            Some("from-the-file".to_owned())
        );
        assert_eq!(
            secret_at(&home.join("missing"), &["sanggar_test_only_key"]),
            None
        );
        let _ = std::fs::remove_dir_all(&home);
    }
}
