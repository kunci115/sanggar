//! The shape of the land under a real place. Heights come from the public Terrarium tiles
//! (Mapzen terrain on AWS Open Data: SRTM and national surveys, no key), are sampled on a
//! square grid around the centre of the area, smoothed, and kept relative to the centre. The
//! same grid lifts the ground, the roads, the buildings, the cameras and the things in view,
//! so nothing floats or sinks. A place with almost no relief stays flat: it is built exactly
//! as it was before there was terrain.

use std::fs;
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

use crate::osm_mesh::SCALE;
use crate::sha1::sha1_hex;

/// Where the height tiles are: `{z}/{x}/{y}.png`, height = R*256 + G + B/256 - 32768 metres.
const TILES: &str = "https://s3.amazonaws.com/elevation-tiles-prod/terrarium";
/// Tile zoom: about 38 m a pixel at the equator, as fine as the 30 m survey behind it.
const ZOOM: u32 = 12;
/// Pixels on one side of a tile.
const TILE: usize = 256;
/// Grid points on one side of the grid read from the tiles (about one per survey pixel).
const COARSE: usize = 33;
/// Grid points on one side of the kept grid: the read grid made four times finer and
/// smoothed, so the ground has no sharp fold for a road to sink under.
pub const SIDE: usize = 129;
/// Less relief than this (metres) is treated as flat ground.
pub const FLAT: f64 = 2.0;
/// The step (scene units) that keeps what lies on the land above the soil under it.
pub const LIFT: f64 = 0.02;
/// The credit a film owes when its land has relief.
pub const CREDIT: &str = "terrain: Mapzen Terrain Tiles (SRTM and others) on AWS Open Data";

/// One network call for a file's bytes.
pub type FetchBytes<'a> = dyn FnMut(&str) -> Result<Vec<u8>, String> + 'a;

/// The land around a place: `n` by `n` heights in metres, relative to the centre, over a
/// square that reaches `half` metres from the centre (row by row from the south, each row
/// from the west). Outside the square the land keeps the height of its edge.
#[derive(Debug, Clone, PartialEq)]
pub struct Terrain {
    /// Metres from the centre to the edge of the grid.
    pub half: f64,
    /// Grid points on one side.
    pub n: usize,
    /// The heights, `n * n` of them.
    pub h: Vec<f64>,
}

impl Terrain {
    /// The land of a scene, when it has one with real relief.
    ///
    /// # Complexity
    /// O(n^2) in the grid side.
    pub fn of(scene: &Value) -> Option<Self> {
        let t = scene.get("terrain")?;
        let n = usize::try_from(t.get("n")?.as_u64()?).ok()?;
        let half = t.get("half")?.as_f64()?;
        let h: Vec<f64> = t
            .get("h")?
            .as_array()?
            .iter()
            .filter_map(Value::as_f64)
            .collect();
        let land = Self { half, n, h };
        (n >= 2 && land.h.len() == n * n && half > 0.0 && land.relief() >= FLAT).then_some(land)
    }

    /// The difference between the highest and the lowest point, in metres.
    ///
    /// # Complexity
    /// O(n^2).
    pub fn relief(&self) -> f64 {
        let low = self.h.iter().copied().fold(f64::INFINITY, f64::min);
        let high = self.h.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if low.is_finite() && high.is_finite() {
            high - low
        } else {
            0.0
        }
    }

    /// The grid as it is kept in a scene file.
    ///
    /// # Complexity
    /// O(n^2).
    pub fn to_json(&self) -> Value {
        let h: Vec<f64> = self.h.iter().map(|v| (v * 100.0).round() / 100.0).collect();
        json!({"half": self.half, "n": self.n, "h": h, "credit": CREDIT})
    }

    /// The height at a grid point (clamped to the grid).
    ///
    /// # Complexity
    /// O(1).
    fn at(&self, col: usize, row: usize) -> f64 {
        let last = self.n.saturating_sub(1);
        self.h
            .get(row.min(last) * self.n + col.min(last))
            .copied()
            .unwrap_or(0.0)
    }

    /// The east or north coordinate (metres) of grid line `i`.
    ///
    /// # Complexity
    /// O(1).
    pub fn line(&self, i: usize) -> f64 {
        let cells = self.n.saturating_sub(1).max(1) as f64;
        -self.half + 2.0 * self.half * i as f64 / cells
    }

    /// The height (metres, relative to the centre) at a point given in metres east and north
    /// of the centre. Each grid square is two flat triangles, the same two the ground mesh
    /// is made of, so what stands on the land touches it exactly.
    ///
    /// # Complexity
    /// O(1).
    pub fn height(&self, x: f64, y: f64) -> f64 {
        let cells = self.n.saturating_sub(1).max(1) as f64;
        let place = |v: f64| ((v + self.half) / (2.0 * self.half) * cells).clamp(0.0, cells);
        let (gx, gy) = (place(x), place(y));
        let (col, row) = (
            (gx.floor() as usize).min(self.n.saturating_sub(2)),
            (gy.floor() as usize).min(self.n.saturating_sub(2)),
        );
        let (u, v) = (gx - col as f64, gy - row as f64);
        let (h00, h10, h01, h11) = (
            self.at(col, row),
            self.at(col + 1, row),
            self.at(col, row + 1),
            self.at(col + 1, row + 1),
        );
        if u >= v {
            h00 + u * (h10 - h00) + v * (h11 - h10)
        } else {
            h00 + u * (h11 - h01) + v * (h01 - h00)
        }
    }
}

/// The tile that holds a point and the point's pixel in it: (tile x, tile y, pixel x, pixel
/// y), in the Web Mercator scheme every map tile uses.
///
/// # Complexity
/// O(1).
pub fn tile_of(lat: f64, lon: f64, zoom: u32) -> (u32, u32, f64, f64) {
    let tiles = f64::from(1u32 << zoom);
    let lat = lat.clamp(-85.0, 85.0).to_radians();
    let fx = ((lon + 180.0) / 360.0).rem_euclid(1.0) * tiles;
    let fy = (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / std::f64::consts::PI) / 2.0 * tiles;
    let fy = fy.clamp(0.0, tiles - 1e-9);
    let (tx, ty) = (fx.floor(), fy.floor());
    let side = TILE as f64;
    (tx as u32, ty as u32, (fx - tx) * side, (fy - ty) * side)
}

/// The heights of one Terrarium tile, row by row from the top, or an error for a picture
/// that is not a whole tile.
///
/// # Complexity
/// O(pixels).
pub fn decode(png: &[u8]) -> Result<Vec<f64>, String> {
    let picture = image::load_from_memory(png)
        .map_err(|e| format!("height tile: {e}"))?
        .to_rgb8();
    if picture.width() as usize != TILE || picture.height() as usize != TILE {
        return Err(format!(
            "height tile: {}x{} is not a tile",
            picture.width(),
            picture.height()
        ));
    }
    Ok(picture
        .pixels()
        .map(|p| {
            let [r, g, b] = p.0;
            f64::from(r) * 256.0 + f64::from(g) + f64::from(b) / 256.0 - 32768.0
        })
        .collect())
}

/// Smooths a grid in place with a 3x3 mean, `passes` times: survey heights in a city carry
/// the roofs of its buildings, and a street must not ripple over them.
///
/// # Complexity
/// O(passes * n^2).
pub fn smooth(h: &mut [f64], n: usize, passes: usize) {
    if n < 3 || h.len() != n * n {
        return;
    }
    for _ in 0..passes {
        let old = h.to_owned();
        let get = |c: usize, r: usize| old.get(r * n + c).copied().unwrap_or(0.0);
        for row in 0..n {
            for col in 0..n {
                let (mut sum, mut count) = (0.0, 0.0);
                for r in row.saturating_sub(1)..=(row + 1).min(n - 1) {
                    for c in col.saturating_sub(1)..=(col + 1).min(n - 1) {
                        sum += get(c, r);
                        count += 1.0;
                    }
                }
                if let Some(cell) = h.get_mut(row * n + col) {
                    *cell = sum / count;
                }
            }
        }
    }
}

/// The land around (`lat0`, `lon0`) out to `half` metres: every grid point is read from the
/// tile it falls in (`tile(x, y)` gives that tile's heights), smoothed, and set relative to
/// the centre.
///
/// # Complexity
/// O(SIDE^2) samples plus one `tile` call per distinct tile (at most four for a film area).
pub fn sample(
    lat0: f64,
    lon0: f64,
    half: f64,
    tile: &mut dyn FnMut(u32, u32) -> Result<Vec<f64>, String>,
) -> Result<Terrain, String> {
    let mut tiles: Vec<((u32, u32), Vec<f64>)> = Vec::new();
    let mut read = Terrain {
        half,
        n: COARSE,
        h: Vec::with_capacity(COARSE * COARSE),
    };
    let per_lat = 111_320.0;
    let per_lon = per_lat * lat0.to_radians().cos().max(0.01);
    for row in 0..COARSE {
        for col in 0..COARSE {
            let (lat, lon) = (
                lat0 + read.line(row) / per_lat,
                lon0 + read.line(col) / per_lon,
            );
            let (tx, ty, px, py) = tile_of(lat, lon, ZOOM);
            if !tiles.iter().any(|(key, _)| *key == (tx, ty)) {
                tiles.push(((tx, ty), tile(tx, ty)?));
            }
            let data = tiles
                .iter()
                .find(|(key, _)| *key == (tx, ty))
                .map_or(&[][..], |(_, d)| d.as_slice());
            let (ix, iy) = ((px as usize).min(TILE - 1), (py as usize).min(TILE - 1));
            read.h
                .push(data.get(iy * TILE + ix).copied().unwrap_or(0.0));
        }
    }
    smooth(&mut read.h, COARSE, 2);
    let mut land = Terrain {
        half,
        n: SIDE,
        h: Vec::with_capacity(SIDE * SIDE),
    };
    for row in 0..SIDE {
        for col in 0..SIDE {
            land.h.push(read.height(land.line(col), land.line(row)));
        }
    }
    smooth(&mut land.h, SIDE, 4);
    let centre = land.h.get(SIDE * SIDE / 2).copied().unwrap_or(0.0);
    for v in &mut land.h {
        *v -= centre;
    }
    Ok(land)
}

/// The real network call for a tile's bytes.
///
/// # Complexity
/// O(1) call, dominated by the network.
pub fn http_bytes(url: &str) -> Result<Vec<u8>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .user_agent("sanggar-film-research/0.1 (personal non-commercial film project)")
        .build()
        .into();
    let mut reply = agent.get(url).call().map_err(|e| format!("{url}: {e}"))?;
    reply
        .body_mut()
        .read_to_vec()
        .map_err(|e| format!("{url}: {e}"))
}

/// The cache file of the land of one area.
///
/// # Complexity
/// O(1).
fn cache_file(cache: &Path, lat: f64, lon: f64, half: f64) -> std::path::PathBuf {
    let key = format!("terrain {lat:.5} {lon:.5} {half:.0} {SIDE} z{ZOOM}");
    cache.join(format!("{}.json", sha1_hex(key.as_bytes())))
}

/// The land of an area as scene JSON, from the cache or the network (then cached). The half
/// width reaches past the radius so the edge of the film area is never the edge of the land.
///
/// # Complexity
/// O(SIDE^2), plus at most four tile downloads the first time.
pub fn fetch(
    lat: f64,
    lon: f64,
    radius: f64,
    cache: &Path,
    get: &mut FetchBytes<'_>,
) -> Result<Value, String> {
    let half = (radius * 1.3).round();
    let file = cache_file(cache, lat, lon, half);
    if let Some(kept) = fs::read_to_string(&file)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    {
        return Ok(kept);
    }
    let land = sample(lat, lon, half, &mut |x, y| {
        decode(&get(&format!("{TILES}/{ZOOM}/{x}/{y}.png"))?)
    })?;
    let doc = land.to_json();
    fs::create_dir_all(cache).map_err(|e| format!("{}: {e}", cache.display()))?;
    fs::write(&file, doc.to_string()).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(doc)
}

/// Lifts one point `[x, y, z]` (scene units) by the land under it; a point without z gets
/// one.
///
/// # Complexity
/// O(1).
fn lift(point: &mut Value, land: &Terrain) {
    let Some(parts) = point.as_array_mut() else {
        return;
    };
    let part = |i: usize| parts.get(i).and_then(Value::as_f64);
    let (Some(x), Some(y)) = (part(0), part(1)) else {
        return;
    };
    let z = part(2).unwrap_or(0.0) + land.height(x / SCALE, y / SCALE) * SCALE + LIFT;
    let z = json!((z * 10_000.0).round() / 10_000.0);
    match parts.get_mut(2) {
        Some(slot) => *slot = z,
        None => parts.push(z),
    }
}

/// Lifts a point or a list of points.
///
/// # Complexity
/// O(k) points.
fn lift_any(value: &mut Value, land: &Terrain) {
    let many = value
        .as_array()
        .is_some_and(|a| a.first().is_some_and(Value::is_array));
    if many {
        for point in value.as_array_mut().into_iter().flatten() {
            lift(point, land);
        }
    } else {
        lift(value, land);
    }
}

/// Puts every camera and every thing of a spec on the land of `scene`: each point keeps its
/// height above the ground and gains the height of the ground under it. Returns true when
/// the place has relief and the spec was lifted; the area is then marked (`terrain: true`)
/// so its meshes are built on the same land. A spec is lifted once only.
///
/// # Complexity
/// O(S * P) for S shots of P props.
pub fn drape_spec(spec: &mut Value, scene: &Value) -> bool {
    let Some(land) = Terrain::of(scene) else {
        return false;
    };
    if spec.get("draped") == Some(&json!(true)) {
        return true;
    }
    for shot in spec
        .get_mut("shots")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        for key in ["from", "to", "look", "look_to"] {
            if let Some(point) = shot.get_mut("camera").and_then(|c| c.get_mut(key)) {
                lift(point, &land);
            }
        }
        for prop in shot
            .get_mut("props")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            for path in ["/at", "/to", "/args/at", "/args/to", "/move/to"] {
                if let Some(point) = prop.pointer_mut(path) {
                    lift_any(point, &land);
                }
            }
        }
    }
    for area in spec
        .get_mut("areas")
        .and_then(Value::as_object_mut)
        .into_iter()
        .flat_map(|areas| areas.values_mut())
    {
        if let Some(fields) = area.as_object_mut() {
            fields.insert("terrain".to_owned(), json!(true));
        }
    }
    if let Some(fields) = spec.as_object_mut() {
        fields.insert("draped".to_owned(), json!(true));
        fields.insert("terrain_credit".to_owned(), json!(CREDIT));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A slope that rises one metre for every ten metres east.
    fn slope() -> Terrain {
        let (n, half) = (5, 100.0);
        let mut land = Terrain {
            half,
            n,
            h: Vec::new(),
        };
        land.h = (0..n * n).map(|i| land.line(i % n) / 10.0).collect();
        land
    }

    #[test]
    fn a_plane_is_read_back_exactly_and_the_edge_goes_on_flat() {
        let land = slope();
        assert!((land.height(0.0, 0.0)).abs() < 1e-9);
        assert!((land.height(37.0, -61.0) - 3.7).abs() < 1e-9);
        assert!((land.height(-80.0, 12.5) + 8.0).abs() < 1e-9);
        assert!(
            (land.height(900.0, 0.0) - 10.0).abs() < 1e-9,
            "past the edge"
        );
        assert!((land.relief() - 20.0).abs() < 1e-9);
    }

    #[test]
    fn the_height_at_a_grid_point_is_the_grid_value() {
        let mut land = slope();
        if let Some(v) = land.h.get_mut(2 * 5 + 3) {
            *v = 42.0;
        }
        assert!((land.height(land.line(3), land.line(2)) - 42.0).abs() < 1e-9);
    }

    #[test]
    fn almost_flat_land_is_no_terrain_at_all() {
        let flat = json!({"terrain": {"half": 100.0, "n": 2, "h": [0.0, 0.5, 1.0, 1.5]}});
        assert_eq!(Terrain::of(&flat), None);
        let hilly = json!({"terrain": {"half": 100.0, "n": 2, "h": [0.0, 0.5, 1.0, 9.0]}});
        assert!(Terrain::of(&hilly).is_some());
        assert_eq!(Terrain::of(&json!({})), None);
    }

    #[test]
    fn the_tile_of_a_known_place_is_the_known_tile() {
        // Yogyakarta at zoom 12; the null island corner sits at the middle of the world.
        let (x, y, px, py) = tile_of(-7.7926, 110.3658, 12);
        assert_eq!((x, y), (3303, 2136));
        assert!((0.0..256.0).contains(&px) && (0.0..256.0).contains(&py));
        assert_eq!(tile_of(0.0, 0.0, 1).0, 1);
        assert_eq!(tile_of(0.0, 0.0, 1).1, 1);
    }

    #[test]
    fn a_tile_is_decoded_by_the_terrarium_rule() {
        let mut picture = image::RgbImage::new(256, 256);
        // 32768 + 100.5 m = R 128, G 100, B 128.
        picture.put_pixel(3, 2, image::Rgb([128, 100, 128]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(picture)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .expect("png");
        let heights = decode(&png).expect("decode");
        assert!((heights[2 * 256 + 3] - 100.5).abs() < 1e-9);
        assert!(decode(b"not a png").is_err());
    }

    #[test]
    fn sampling_follows_the_tiles_and_is_relative_to_the_centre() {
        // Every pixel's height is its column: the land rises to the east only.
        let mut calls = 0;
        let land = sample(-7.79, 110.36, 400.0, &mut |_, _| {
            calls += 1;
            Ok((0..256 * 256).map(|i| (i % 256) as f64 * 3.0).collect())
        })
        .expect("land");
        assert!(calls <= 4, "{calls}");
        assert_eq!(land.h.len(), SIDE * SIDE);
        assert!(land.height(0.0, 0.0).abs() < 1e-9);
        assert!(land.height(350.0, 0.0) > land.height(-350.0, 0.0));
    }

    #[test]
    fn smoothing_takes_a_spike_down() {
        let mut h = vec![0.0; 25];
        h[12] = 9.0;
        smooth(&mut h, 5, 1);
        assert!((h[12] - 1.0).abs() < 1e-9);
        assert!(
            (h.iter().sum::<f64>() - 9.0).abs() < 1e-6,
            "no height is lost inside"
        );
    }

    #[test]
    fn a_spec_is_lifted_once_and_keeps_heights_above_ground() {
        let land = slope();
        let scene = json!({"terrain": land.to_json()});
        let u = |m: f64| m * SCALE;
        let mut spec = json!({"areas": {"place": {"query": "x"}}, "shots": [{
            "camera": {"from": [u(50.0), 0.0, 1.0], "look": [u(-50.0), 0.0, 0.0]},
            "props": [
                {"kind": "person", "at": [u(20.0), 0.0, 0.0], "face": [u(30.0), 0.0]},
                {"kind": "build", "name": "kendaraan", "args": {"at": [u(10.0), 0.0, 0.02]},
                 "move": {"to": [u(40.0), 0.0, 0.02]}},
                {"kind": "trees", "at": [[u(-10.0), 0.0, 0.0], [u(-20.0), 0.0]]}]}]});
        assert!(drape_spec(&mut spec, &scene));
        let z = |path: &str| spec.pointer(path).and_then(Value::as_f64).expect(path);
        assert!((z("/shots/0/camera/from/2") - (1.0 + u(5.0) + LIFT)).abs() < 1e-3);
        assert!((z("/shots/0/camera/look/2") - (u(-5.0) + LIFT)).abs() < 1e-3);
        assert!((z("/shots/0/props/0/at/2") - (u(2.0) + LIFT)).abs() < 1e-3);
        assert_eq!(
            spec.pointer("/shots/0/props/0/face")
                .and_then(Value::as_array)
                .map(Vec::len),
            Some(2)
        );
        assert!((z("/shots/0/props/1/move/to/2") - (0.02 + u(4.0) + LIFT)).abs() < 1e-3);
        assert!((z("/shots/0/props/2/at/1/2") - (u(-2.0) + LIFT)).abs() < 1e-3);
        assert_eq!(spec.pointer("/areas/place/terrain"), Some(&json!(true)));
        let once = spec.clone();
        assert!(drape_spec(&mut spec, &scene));
        assert_eq!(spec, once, "a second pass changes nothing");
        assert!(!drape_spec(&mut json!({"shots": []}), &json!({})));
    }
}
