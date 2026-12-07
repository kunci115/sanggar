//! Generates what Tauri needs at compile time.

/// Runs Tauri's build step.
///
/// # Complexity
/// O(n) in the size of the configuration.
fn main() {
    tauri_build::build()
}
