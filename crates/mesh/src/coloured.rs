//! Meshes with a colour on every vertex, as the film's stage reads them: reading and writing
//! such a PLY, fitting several of them together like Lego, and tidying one made from a picture.
//! These were two small Python programs (`assemble.py`, `enhance.py`); they are Rust now.

use std::path::{Path, PathBuf};

use crate::Mesh;

/// A mesh with a colour on every vertex.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Coloured {
    /// Where each vertex is.
    pub xyz: Vec<[f32; 3]>,
    /// Red, green, blue and alpha of each vertex.
    pub rgba: Vec<[u8; 4]>,
    /// The three vertices of each face.
    pub faces: Vec<[u32; 3]>,
}

/// One part of an assembled object: a mesh fitted to a box.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// The PLY of the part.
    pub file: PathBuf,
    /// Whether the part's x and y are swapped first (a part seen from the left).
    pub remap: bool,
    /// The middle of the box.
    pub centre: [f64; 3],
    /// The size of the box.
    pub size: [f64; 3],
}

/// Reads a binary little-endian PLY of triangles with optional `red green blue alpha`.
///
/// # Complexity
/// O(v + f) in the vertices and faces.
pub fn read_coloured_ply(path: &Path) -> Result<Coloured, String> {
    let raw = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mark = b"end_header\n";
    let end = raw
        .windows(mark.len())
        .position(|w| w == mark)
        .ok_or("not a PLY: no end_header")?
        + mark.len();
    let head = String::from_utf8_lossy(raw.get(..end).ok_or("short file")?).into_owned();
    let count = |what: &str| -> Result<usize, String> {
        head.lines()
            .find_map(|l| l.strip_prefix(what))
            .and_then(|r| r.trim().parse().ok())
            .ok_or_else(|| format!("the PLY has no `{}`", what.trim()))
    };
    let (n, m) = (count("element vertex ")?, count("element face ")?);
    // The vertex properties, in order, each with its width and name.
    let mut props: Vec<(usize, String)> = Vec::new();
    let mut in_vertex = false;
    for line in head.lines() {
        if line.starts_with("element ") {
            in_vertex = line.starts_with("element vertex ");
        } else if in_vertex && line.starts_with("property ") {
            let mut w = line.split_whitespace().skip(1);
            let width = match w.next() {
                Some("float" | "int" | "uint") => 4,
                Some("double") => 8,
                Some("uchar" | "char") => 1,
                Some("short" | "ushort") => 2,
                other => return Err(format!("unsupported PLY property {other:?}")),
            };
            props.push((width, w.next().unwrap_or("").to_owned()));
        }
    }
    let stride: usize = props.iter().map(|p| p.0).sum();
    let mut offset = vec![0usize; props.len()];
    let mut at = 0;
    for (o, p) in offset.iter_mut().zip(&props) {
        *o = at;
        at += p.0;
    }
    let find = |name: &str| props.iter().position(|p| p.1 == name);
    let body = raw.get(end..).ok_or("short file")?;
    let float = |row: usize, name: &str| -> Result<f32, String> {
        let k = find(name).ok_or_else(|| format!("the PLY has no `{name}`"))?;
        let s = row * stride + offset.get(k).copied().unwrap_or(0);
        let b = body.get(s..s + 4).ok_or("short file")?;
        Ok(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let byte = |row: usize, name: &str| -> Option<u8> {
        let k = find(name)?;
        body.get(row * stride + offset.get(k).copied()?).copied()
    };
    let mut mesh = Coloured::default();
    for row in 0..n {
        mesh.xyz
            .push([float(row, "x")?, float(row, "y")?, float(row, "z")?]);
        mesh.rgba.push([
            byte(row, "red").unwrap_or(200),
            byte(row, "green").unwrap_or(200),
            byte(row, "blue").unwrap_or(200),
            byte(row, "alpha").unwrap_or(255),
        ]);
    }
    let mut at = n * stride;
    for _ in 0..m {
        let k = *body.get(at).ok_or("short file")? as usize;
        let ids: Vec<u32> = (0..k)
            .map(|i| {
                let s = at + 1 + 4 * i;
                body.get(s..s + 4)
                    .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    .ok_or_else(|| "short file".to_owned())
            })
            .collect::<Result<_, _>>()?;
        for w in 1..k.saturating_sub(1) {
            mesh.faces.push([ids[0], ids[w], ids[w + 1]]);
        }
        at += 1 + 4 * k;
    }
    if mesh.faces.iter().flatten().any(|&i| i as usize >= n) {
        return Err("a face names a vertex that is not there".to_owned());
    }
    Ok(mesh)
}

/// Writes `mesh` as a binary little-endian PLY with colours.
///
/// # Complexity
/// O(v + f).
pub fn write_coloured_ply(mesh: &Coloured, path: &Path) -> Result<(), String> {
    let mut out = format!(
        "ply\nformat binary_little_endian 1.0\nelement vertex {}\nproperty float x\nproperty float y\n\
         property float z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\n\
         property uchar alpha\nelement face {}\nproperty list uchar int vertex_indices\nend_header\n",
        mesh.xyz.len(),
        mesh.faces.len()
    )
    .into_bytes();
    for (p, c) in mesh.xyz.iter().zip(&mesh.rgba) {
        for x in p {
            out.extend_from_slice(&x.to_le_bytes());
        }
        out.extend_from_slice(c);
    }
    for f in &mesh.faces {
        out.push(3);
        for i in f {
            out.extend_from_slice(&(*i as i32).to_le_bytes());
        }
    }
    std::fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))
}

/// Puts the parts together like Lego: each is stretched to the size of its box and centred on
/// it. A part with `remap` has its x and y swapped first.
///
/// # Complexity
/// O(v + f) in the vertices and faces of all the parts.
pub fn assemble(parts: &[Part]) -> Result<Coloured, String> {
    if parts.is_empty() {
        return Err("there are no parts".to_owned());
    }
    let mut all = Coloured::default();
    for part in parts {
        let mut one = read_coloured_ply(&part.file)?;
        if one.xyz.is_empty() {
            return Err(format!("{} has no vertices", part.file.display()));
        }
        let mut p: Vec<[f64; 3]> = one
            .xyz
            .iter()
            .map(|v| {
                let v = v.map(f64::from);
                if part.remap { [v[1], v[0], v[2]] } else { v }
            })
            .collect();
        let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
        for v in &p {
            for a in 0..3 {
                low[a] = low[a].min(v[a]);
                high[a] = high[a].max(v[a]);
            }
        }
        for v in &mut p {
            for a in 0..3 {
                let size = (high[a] - low[a]).max(1e-6);
                let want = part.size[a].max(0.005);
                v[a] = (v[a] - (low[a] + high[a]) / 2.0) / size * want + part.centre[a];
            }
        }
        let base = all.xyz.len() as u32;
        all.xyz.extend(p.iter().map(|v| v.map(|x| x as f32)));
        all.rgba.append(&mut one.rgba);
        all.faces
            .extend(one.faces.iter().map(|f| f.map(|i| i + base)));
    }
    Ok(all)
}

/// What `enhance` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Enhanced {
    /// Faces before and after.
    pub faces: (usize, usize),
    /// Connected pieces kept.
    pub pieces: usize,
}

/// A piece smaller than this share of the biggest one is a speck.
const KEEP: f32 = 0.12;
/// A thing darker than this on average (0 to 255) is lifted towards it so its shape can be read.
const BRIGHT: f32 = 105.0;
/// How much more saturated the colours are made.
const SATURATION: f32 = 1.12;

/// Tidies a mesh made from one picture: faces with no area and floating specks go, the
/// stair-steps of the marching grid are smoothed away without making the thing smaller, and the
/// colours are evened out, a little more saturated, and a very dark thing is lifted.
///
/// # Complexity
/// O((v + f) α(v) + rounds · (v + f)) in the vertices and faces.
pub fn enhance(mesh: &mut Coloured) -> Enhanced {
    let before = mesh.faces.len();
    let area = |f: &[u32; 3]| {
        let p = |i: u32| mesh.xyz[i as usize];
        let (a, b, c) = (p(f[0]), p(f[1]), p(f[2]));
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt()
    };
    let kept: Vec<[u32; 3]> = mesh
        .faces
        .iter()
        .copied()
        .filter(|f| f[0] != f[1] && f[1] != f[2] && f[0] != f[2] && area(f) > 1e-12)
        .collect();
    mesh.faces = kept;
    let pieces = drop_specks(mesh);
    let mut shape = Mesh {
        uvs: vec![[0.0; 2]; mesh.xyz.len()],
        positions: std::mem::take(&mut mesh.xyz),
        triangles: std::mem::take(&mut mesh.faces),
    };
    crate::smooth::taubin_with(&mut shape, 0.55, -0.58, 14);
    mesh.xyz = shape.positions;
    mesh.faces = shape.triangles;
    enrich(mesh);
    Enhanced {
        faces: (before, mesh.faces.len()),
        pieces,
    }
}

/// Drops the connected pieces with fewer than `KEEP` of the biggest piece's faces, and the
/// vertices nothing uses. Returns the pieces kept.
///
/// # Complexity
/// O((v + f) α(v)): one union-find pass.
fn drop_specks(mesh: &mut Coloured) -> usize {
    let n = mesh.xyz.len();
    let mut parent: Vec<u32> = (0..n as u32).collect();
    /// The set a vertex belongs to.
    ///
    /// # Complexity
    /// O(α(n)) amortised.
    fn root(parent: &mut [u32], mut i: u32) -> u32 {
        while parent[i as usize] != i {
            parent[i as usize] = parent[parent[i as usize] as usize];
            i = parent[i as usize];
        }
        i
    }
    for f in &mesh.faces {
        let (a, b, c) = (
            root(&mut parent, f[0]),
            root(&mut parent, f[1]),
            root(&mut parent, f[2]),
        );
        parent[b as usize] = a;
        parent[c as usize] = a;
    }
    let mut size = vec![0usize; n];
    for f in &mesh.faces {
        size[root(&mut parent, f[0]) as usize] += 1;
    }
    let biggest = size.iter().copied().max().unwrap_or(0);
    let keep = |s: usize| s as f32 >= KEEP * biggest as f32 && s > 0;
    let pieces = size.iter().filter(|&&s| keep(s)).count();
    let faces: Vec<[u32; 3]> = mesh
        .faces
        .iter()
        .copied()
        .filter(|f| keep(size[root(&mut parent, f[0]) as usize]))
        .collect();
    let mut remap = vec![u32::MAX; n];
    let (mut xyz, mut rgba) = (Vec::new(), Vec::new());
    for f in &faces {
        for &i in f {
            if remap[i as usize] == u32::MAX {
                remap[i as usize] = xyz.len() as u32;
                xyz.push(mesh.xyz[i as usize]);
                rgba.push(mesh.rgba[i as usize]);
            }
        }
    }
    mesh.faces = faces.iter().map(|f| f.map(|i| remap[i as usize])).collect();
    mesh.xyz = xyz;
    mesh.rgba = rgba;
    pieces
}

/// Averages each colour with its neighbours twice, adds saturation and lifts a dark thing.
///
/// # Complexity
/// O(v + f).
fn enrich(mesh: &mut Coloured) {
    let n = mesh.xyz.len();
    let mut near = vec![Vec::new(); n];
    for f in &mesh.faces {
        for k in 0..3 {
            let (a, b) = (f[k] as usize, f[(k + 1) % 3] as usize);
            near[a].push(b as u32);
            near[b].push(a as u32);
        }
    }
    for l in &mut near {
        l.sort_unstable();
        l.dedup();
    }
    let mut c: Vec<[f32; 3]> = mesh
        .rgba
        .iter()
        .map(|v| [v[0], v[1], v[2]].map(f32::from))
        .collect();
    for _ in 0..2 {
        let next: Vec<[f32; 3]> = (0..n)
            .map(|i| {
                let l = &near[i];
                if l.is_empty() {
                    return c[i];
                }
                let mut m = [0.0f32; 3];
                for &j in l {
                    for (a, x) in m.iter_mut().zip(c[j as usize]) {
                        *a += x;
                    }
                }
                std::array::from_fn(|a| 0.5 * c[i][a] + 0.5 * m[a] / l.len() as f32)
            })
            .collect();
        c = next;
    }
    for v in &mut c {
        let grey = (v[0] + v[1] + v[2]) / 3.0;
        *v = v.map(|x| (grey + (x - grey) * SATURATION).clamp(0.0, 255.0));
    }
    let mean = c.iter().flatten().sum::<f32>() / (3 * n.max(1)) as f32;
    if mean < BRIGHT {
        // A gamma lift keeps the blacks black and opens up the shadows of a dark thing.
        let gamma = (BRIGHT / 255.0).ln() / (mean.max(1.0) / 255.0).ln();
        for v in &mut c {
            *v = v.map(|x| 255.0 * (x / 255.0).powf(gamma));
        }
    }
    for (o, v) in mesh.rgba.iter_mut().zip(&c) {
        o[0] = v[0] as u8;
        o[1] = v[1] as u8;
        o[2] = v[2] as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tri(at: f32, colour: u8) -> Coloured {
        Coloured {
            xyz: vec![[at, 0.0, 0.0], [at + 1.0, 0.0, 0.0], [at, 1.0, 0.0]],
            rgba: vec![[colour, 0, 0, 255]; 3],
            faces: vec![[0, 1, 2]],
        }
    }

    #[test]
    fn a_coloured_ply_survives_a_round_trip() {
        let dir = std::env::temp_dir().join(format!("sanggar-col-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap_or_default();
        let one = tri(2.0, 90);
        let file = dir.join("a.ply");
        write_coloured_ply(&one, &file).unwrap_or_default();
        assert_eq!(read_coloured_ply(&file), Ok(one));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn parts_are_fitted_to_their_boxes_and_numbered_on() {
        let dir = std::env::temp_dir().join(format!("sanggar-asm-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap_or_default();
        let file = dir.join("p.ply");
        write_coloured_ply(&tri(5.0, 10), &file).unwrap_or_default();
        let part = |centre: f64| Part {
            file: file.clone(),
            remap: false,
            centre: [centre, 0.0, 0.0],
            size: [2.0, 4.0, 1.0],
        };
        let made = assemble(&[part(0.0), part(10.0)]).unwrap_or_default();
        assert_eq!(made.faces, vec![[0, 1, 2], [3, 4, 5]]);
        let xs = || made.xyz.iter().map(|v| f64::from(v[0]));
        assert!(
            (xs().fold(f64::MAX, f64::min) + 1.0).abs() < 1e-5,
            "starts at -1"
        );
        assert!(
            (xs().fold(f64::MIN, f64::max) - 11.0).abs() < 1e-5,
            "ends at 11"
        );
        assert!(assemble(&[]).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_speck_goes_and_a_dark_thing_is_lifted() {
        let mut big = Coloured::default();
        for k in 0..10 {
            let o = big.xyz.len() as u32;
            let x = k as f32 * 3.0;
            big.xyz
                .extend([[x, 0.0, 0.0], [x + 1.0, 0.0, 0.0], [x, 1.0, 0.0]]);
            big.rgba.extend([[20, 20, 20, 255]; 3]);
            big.faces.push([o, o + 1, o + 2]);
        }
        // The ten triangles are ten pieces of one face each, so none is a speck.
        let report = enhance(&mut big.clone());
        assert_eq!(report.pieces, 10);
        // One big piece (a strip of ten faces) and one lone triangle far away.
        let mut strip = Coloured {
            xyz: (0..12)
                .map(|i| [(i / 2) as f32, (i % 2) as f32, 0.0])
                .collect(),
            rgba: vec![[20, 20, 20, 255]; 12],
            faces: Vec::new(),
        };
        for i in 0..10u32 {
            strip.faces.push([i, i + 1, i + 2]);
        }
        let o = strip.xyz.len() as u32;
        strip
            .xyz
            .extend([[50.0, 0.0, 0.0], [51.0, 0.0, 0.0], [50.0, 1.0, 0.0]]);
        strip.rgba.extend([[20, 20, 20, 255]; 3]);
        strip.faces.push([o, o + 1, o + 2]);
        let report = enhance(&mut strip);
        assert_eq!(report.pieces, 1, "the lone triangle is a speck");
        assert!(
            strip.rgba.iter().all(|c| c[0] > 20),
            "the dark colours were lifted"
        );
    }
}
