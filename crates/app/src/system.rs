//! Facts about the machine.

use std::process::Command;

use sanggar_engine::governor::free_percent;

/// The output of a system command.
///
/// # Complexity
/// O(n) in the size of the output.
fn output_of(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    String::from_utf8(output.stdout).ok()
}

/// Physical memory in bytes.
///
/// # Complexity
/// O(1).
pub fn total_ram() -> Option<u64> {
    output_of("/usr/sbin/sysctl", &["-n", "hw.memsize"]).and_then(|text| text.trim().parse().ok())
}

/// Share of memory still free, when macOS can tell.
///
/// # Complexity
/// O(1).
pub fn free_memory() -> Option<u8> {
    output_of("/usr/bin/memory_pressure", &["-Q"]).and_then(|text| free_percent(&text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_this_machine() {
        assert!(total_ram().is_some_and(|bytes| bytes >= 1 << 30));
        assert!(free_memory().is_some_and(|percent| percent <= 100));
    }
}
