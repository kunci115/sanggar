//! `cargo run --release --example clean -- IN.obj OUT.ply`: reads, cleans and writes a scan.
#![allow(missing_docs, clippy::print_stdout)]

/// Reads, cleans and writes the scan named on the command line.
///
/// # Complexity
/// O(n log n) in the faces.
fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let (from, to) = (args.get(1).ok_or("IN.obj")?, args.get(2).ok_or("OUT.ply")?);
    let began = std::time::Instant::now();
    let mut mesh = sanggar_mesh::read_obj(std::path::Path::new(from))?;
    let before = mesh.counts();
    let dropped = sanggar_mesh::drop_small_islands(&mut mesh, 0.03);
    sanggar_mesh::write_ply(&mesh, std::path::Path::new(to))?;
    println!(
        "{before:?} -> {:?}, dropped {dropped} faces, {:?}",
        mesh.counts(),
        began.elapsed()
    );
    Ok(())
}
