//! Reading a scan: an OBJ file with its texture coordinates.

use std::path::Path;

use crate::Mesh;

/// The mesh of the OBJ file at `path`, all its objects joined.
///
/// # Complexity
/// O(n) in the size of the file.
pub fn read_obj(path: &Path) -> Result<Mesh, String> {
    let options = tobj::LoadOptions {
        triangulate: true,
        single_index: true,
        ..tobj::LoadOptions::default()
    };
    // The pictures are found by their names; the material file is not read (a malformed one makes
    // the reader panic).
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let (models, _) = tobj::load_obj_buf(&mut std::io::BufReader::new(file), &options, |_| {
        Ok((Vec::new(), Default::default()))
    })
    .map_err(|e| e.to_string())?;
    let mut mesh = Mesh::default();
    for model in models {
        let part = model.mesh;
        let first = u32::try_from(mesh.positions.len()).map_err(|_| "too many vertices")?;
        let count = part.positions.len() / 3;
        mesh.positions
            .extend(part.positions.as_chunks::<3>().0.iter().copied());
        if part.texcoords.len() / 2 == count {
            mesh.uvs
                .extend(part.texcoords.as_chunks::<2>().0.iter().copied());
        } else {
            mesh.uvs.extend(std::iter::repeat_n([0.0, 0.0], count));
        }
        mesh.triangles.extend(
            part.indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| t.map(|i| first + i)),
        );
    }
    if mesh.triangles.is_empty() {
        return Err("the file holds no faces".to_owned());
    }
    Ok(mesh)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn an_obj_with_texture_coordinates_is_read_with_one_uv_to_a_vertex() {
        let dir = std::env::temp_dir().join(format!("sanggar-mesh-read-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("quad.obj");
        std::fs::write(
            &file,
            "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\n\
             f 1/1 2/2 3/3 4/4\n",
        )
        .unwrap();
        let mesh = read_obj(&file).unwrap();
        assert_eq!(mesh.counts(), (2, 4), "the quad was cut in two");
        assert_eq!(mesh.uvs.len(), 4);
        assert_eq!(mesh.uvs[2], [1.0, 1.0]);
        assert!(read_obj(&dir.join("none.obj")).is_err());
        std::fs::write(dir.join("empty.obj"), "v 0 0 0\n").unwrap();
        assert!(read_obj(&dir.join("empty.obj")).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
