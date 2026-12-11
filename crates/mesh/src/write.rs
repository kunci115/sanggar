//! Writing the light mesh the stage reads: a binary PLY with normals and texture coordinates.

use std::io::Write;
use std::path::Path;

use crate::Mesh;

/// Writes `mesh` to `path` as a little-endian binary PLY with `x y z nx ny nz s t` for each
/// vertex.
///
/// # Complexity
/// O(n) in the size of the mesh.
pub fn write_ply(mesh: &Mesh, path: &Path) -> Result<(), String> {
    let normal = crate::topology::smooth_normals(mesh);
    let mut out = Vec::with_capacity(mesh.positions.len() * 32 + mesh.triangles.len() * 13 + 300);
    write!(
        out,
        "ply\nformat binary_little_endian 1.0\nelement vertex {}\n\
         property float x\nproperty float y\nproperty float z\n\
         property float nx\nproperty float ny\nproperty float nz\n\
         property float s\nproperty float t\n\
         element face {}\nproperty list uchar uint vertex_indices\nend_header\n",
        mesh.positions.len(),
        mesh.triangles.len()
    )
    .map_err(|e| e.to_string())?;
    for ((p, n), uv) in mesh.positions.iter().zip(&normal).zip(&mesh.uvs) {
        for value in p.iter().chain(n).chain(uv) {
            out.extend_from_slice(&value.to_le_bytes());
        }
    }
    for t in &mesh.triangles {
        out.push(3);
        for i in t {
            out.extend_from_slice(&i.to_le_bytes());
        }
    }
    std::fs::write(path, out).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn a_ply_has_the_header_the_vertices_with_uvs_and_the_faces() {
        let mesh = Mesh {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            triangles: vec![[0, 1, 2]],
        };
        let file = std::env::temp_dir().join(format!("sanggar-mesh-{}.ply", std::process::id()));
        write_ply(&mesh, &file).unwrap();
        let bytes = std::fs::read(&file).unwrap();
        let end = bytes
            .windows(11)
            .position(|w| w == b"end_header\n")
            .unwrap()
            + 11;
        let header = String::from_utf8_lossy(&bytes[..end]);
        assert!(header.contains("element vertex 3") && header.contains("property float t"));
        assert_eq!(
            bytes.len(),
            end + 3 * 32 + 13,
            "three vertices and one face"
        );
        let nz = f32::from_le_bytes(bytes[end + 20..end + 24].try_into().unwrap());
        assert!((nz - 1.0).abs() < 1e-6, "the normal of a flat triangle");
        let _ = std::fs::remove_file(file);
    }
}
