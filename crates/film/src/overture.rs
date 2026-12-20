//! Buildings the street map does not have. Overture Maps joins OpenStreetMap with building
//! outlines found by machines in aerial pictures (Google Open Buildings, Microsoft ML
//! Buildings); in much of Indonesia those add a third more houses. Their heights are not
//! known (Overture's heights are OpenStreetMap's own), so only the outlines that stand on
//! ground the street map leaves empty are taken, as low houses. The data are read from the
//! public building tiles (one PMTiles file, read by byte range: a few small requests), cached
//! per area, and credited. Data (c) OpenStreetMap contributors, Overture Maps Foundation,
//! Google, Microsoft: ODbL / CDLA-Permissive.

use std::fs;
use std::io::Read;
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

use crate::osm::project;
use crate::sha1::sha1_hex;

/// Where the releases are listed (`latest` names the newest).
const CATALOG: &str = "https://stac.overturemaps.org/catalog.json";
/// Where the building tiles of a release are.
const TILES: &str = "https://tiles.overturemaps.org";
/// The credit a film owes when it shows these outlines.
pub const CREDIT: &str = "extra building outlines: Overture Maps Foundation (Google Open \
     Buildings, Microsoft ML Buildings)";

/// One network call for `len` bytes of a file from `offset` (the whole file for `len` 0).
pub type FetchRange<'a> = dyn FnMut(&str, u64, u64) -> Result<Vec<u8>, String> + 'a;

/// The real network call of [`FetchRange`].
///
/// # Complexity
/// O(1) call, dominated by the network.
pub fn http_range(url: &str, offset: u64, len: u64) -> Result<Vec<u8>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .user_agent("sanggar-film-research/0.1 (personal non-commercial film project)")
        .build()
        .into();
    let mut ask = agent.get(url);
    if len > 0 {
        ask = ask.header("Range", format!("bytes={offset}-{}", offset + len - 1));
    }
    let mut reply = ask.call().map_err(|e| format!("{url}: {e}"))?;
    reply
        .body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| format!("{url}: {e}"))
}

/// Reads one varint at `*i` and moves past it.
///
/// # Complexity
/// O(1) (at most ten bytes).
fn varint(b: &[u8], i: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *b.get(*i)?;
        *i += 1;
        value |= u64::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return Some(value);
        }
    }
    None
}

/// Unpacks gzip bytes (at most 64 MiB, so a broken file cannot fill the memory).
///
/// # Complexity
/// O(output).
fn gunzip(b: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(b)
        .take(64 * 1024 * 1024)
        .read_to_end(&mut out)
        .map_err(|e| format!("building tiles: {e}"))?;
    Ok(out)
}

/// The parts of a PMTiles (version 3) header this reader needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    /// Offset and length of the root directory.
    pub root: (u64, u64),
    /// Offset of the leaf directories.
    pub leaves: u64,
    /// Offset of the tile data.
    pub data: u64,
    /// The deepest zoom of the file.
    pub max_zoom: u8,
}

/// Reads the header (the first 127 bytes of the file); only gzip files are understood.
///
/// # Complexity
/// O(1).
pub fn header(b: &[u8]) -> Result<Header, String> {
    let word = |at: usize| {
        b.get(at..at + 8)
            .and_then(|s| <[u8; 8]>::try_from(s).ok())
            .map(u64::from_le_bytes)
    };
    let byte = |at: usize| b.get(at).copied();
    let (Some(root), Some(root_len), Some(leaves), Some(data)) =
        (word(8), word(16), word(40), word(56))
    else {
        return Err("building tiles: the header is cut short".to_owned());
    };
    if b.get(..7) != Some(b"PMTiles") || byte(7) != Some(3) {
        return Err("building tiles: not a PMTiles v3 file".to_owned());
    }
    if byte(97) != Some(2) || byte(98) != Some(2) {
        return Err("building tiles: not gzip".to_owned());
    }
    Ok(Header {
        root: (root, root_len),
        leaves,
        data,
        max_zoom: byte(101).unwrap_or(14),
    })
}

/// One directory entry: tiles `id .. id + run` are at `offset` (`len` bytes); a run of 0
/// points at a leaf directory instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// The first tile id.
    pub id: u64,
    /// How many tiles share the data; 0 for a leaf directory.
    pub run: u64,
    /// Bytes of the data.
    pub len: u64,
    /// Where the data are, from the start of their section.
    pub offset: u64,
}

/// The entries of a directory (already unpacked): ids as differences, then runs, lengths
/// and offsets, where an offset of 0 means "right after the entry before".
///
/// # Complexity
/// O(n) entries.
pub fn entries(b: &[u8]) -> Option<Vec<Entry>> {
    let mut i = 0;
    let n = usize::try_from(varint(b, &mut i)?).ok()?;
    if n > b.len() {
        return None;
    }
    let mut out = Vec::with_capacity(n);
    let mut id = 0u64;
    for _ in 0..n {
        id = id.checked_add(varint(b, &mut i)?)?;
        out.push(Entry {
            id,
            run: 0,
            len: 0,
            offset: 0,
        });
    }
    for e in &mut out {
        e.run = varint(b, &mut i)?;
    }
    for e in &mut out {
        e.len = varint(b, &mut i)?;
    }
    let mut after = 0u64;
    for e in &mut out {
        let raw = varint(b, &mut i)?;
        e.offset = if raw == 0 { after } else { raw - 1 };
        after = e.offset.checked_add(e.len)?;
    }
    Some(out)
}

/// The id of a tile in a PMTiles file: all the tiles of the shallower zooms, then the place
/// of (x, y) along the Hilbert curve of its zoom.
///
/// # Complexity
/// O(z).
pub fn tile_id(z: u8, x: u32, y: u32) -> u64 {
    let z = z.min(26);
    let before: u64 = (0..z).map(|i| 1u64 << (2 * u32::from(i))).sum();
    let n = 1u64 << z;
    let (mut x, mut y, mut d) = (u64::from(x), u64::from(y), 0u64);
    let mut s = n >> 1;
    while s > 0 {
        let (rx, ry) = (u64::from(x & s > 0), u64::from(y & s > 0));
        d += s * s * ((3 * rx) ^ ry);
        if ry == 0 {
            if rx == 1 {
                x = (n - 1).saturating_sub(x);
                y = (n - 1).saturating_sub(y);
            }
            std::mem::swap(&mut x, &mut y);
        }
        s >>= 1;
    }
    before + d
}

/// The unpacked bytes of one tile of a PMTiles file, or `None` where the file has no tile.
///
/// # Complexity
/// O(log n) per directory, at most four directories and one tile: at most six requests.
pub fn tile(
    url: &str,
    z: u8,
    x: u32,
    y: u32,
    get: &mut FetchRange<'_>,
) -> Result<Option<Vec<u8>>, String> {
    let head = header(&get(url, 0, 127)?)?;
    let id = tile_id(z.min(head.max_zoom), x, y);
    let (mut at, mut len) = head.root;
    for _ in 0..4 {
        let list = entries(&gunzip(&get(url, at, len)?)?)
            .ok_or("building tiles: a directory is broken")?;
        let found = list.partition_point(|e| e.id <= id);
        let Some(e) = found.checked_sub(1).and_then(|i| list.get(i)) else {
            return Ok(None);
        };
        if e.run == 0 {
            (at, len) = (head.leaves + e.offset, e.len);
        } else if id < e.id + e.run {
            return gunzip(&get(url, head.data + e.offset, e.len)?).map(Some);
        } else {
            return Ok(None);
        }
    }
    Ok(None)
}

/// One field of a protobuf message: its number and its value.
enum Wire<'a> {
    /// A varint.
    Int(u64),
    /// Bytes (a text, a packed list or a message).
    Bytes(&'a [u8]),
}

/// The fields of a protobuf message, in order; reading stops at the first broken field.
///
/// # Complexity
/// O(n) in the message.
fn fields(b: &[u8]) -> Vec<(u64, Wire<'_>)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let Some(key) = varint(b, &mut i) else { break };
        let value = match key & 7 {
            0 => varint(b, &mut i).map(Wire::Int),
            2 => varint(b, &mut i)
                .and_then(|n| usize::try_from(n).ok())
                .and_then(|n| {
                    let part = b.get(i..i.checked_add(n)?)?;
                    i += n;
                    Some(Wire::Bytes(part))
                }),
            1 => b.get(i..i + 8).map(|part| {
                i += 8;
                Wire::Bytes(part)
            }),
            5 => b.get(i..i + 4).map(|part| {
                i += 4;
                Wire::Bytes(part)
            }),
            _ => None,
        };
        let Some(value) = value else { break };
        out.push((key >> 3, value));
    }
    out
}

/// A packed list of varints.
///
/// # Complexity
/// O(n).
fn packed(b: &[u8]) -> Vec<u64> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(v) = varint(b, &mut i) {
        out.push(v);
    }
    out
}

/// A varint read back as a signed step.
///
/// # Complexity
/// O(1).
fn zigzag(v: u64) -> f64 {
    ((v >> 1) as i64 ^ -((v & 1) as i64)) as f64
}

/// The first ring of a polygon's drawing commands, in tile units.
///
/// # Complexity
/// O(n) commands.
fn first_ring(commands: &[u64]) -> Vec<[f64; 2]> {
    let (mut ring, mut at) = (Vec::new(), [0.0, 0.0]);
    let mut i = 0;
    while let Some(head) = commands.get(i) {
        i += 1;
        let (kind, count) = (head & 7, (head >> 3) as usize);
        match kind {
            1 | 2 => {
                if kind == 1 && !ring.is_empty() {
                    return ring;
                }
                for _ in 0..count {
                    let (Some(dx), Some(dy)) = (commands.get(i), commands.get(i + 1)) else {
                        return ring;
                    };
                    i += 2;
                    at = [at[0] + zigzag(*dx), at[1] + zigzag(*dy)];
                    ring.push(at);
                }
            }
            _ => return ring,
        }
    }
    ring
}

/// The building outlines of one vector tile that did not come from OpenStreetMap, in metres
/// east and north of (`lat0`, `lon0`): `[{"id", "pts", "from"}]`.
///
/// # Complexity
/// O(bytes of the tile).
pub fn machine_buildings(tile: &[u8], zxy: (u8, u32, u32), lat0: f64, lon0: f64) -> Vec<Value> {
    let (z, tx, ty) = zxy;
    let world = f64::from(1u32 << z.min(30));
    let mut out = Vec::new();
    for (number, layer) in fields(tile) {
        let (3, Wire::Bytes(layer)) = (number, layer) else {
            continue;
        };
        let parts = fields(layer);
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        let named = parts
            .iter()
            .any(|(n, v)| matches!((n, v), (1, Wire::Bytes(b)) if *b == b"building"));
        if !named {
            continue;
        }
        let mut keys: Vec<String> = Vec::new();
        // A value is kept only when it is a text: the source and the id are.
        let mut values: Vec<Option<String>> = Vec::new();
        let mut extent = 4096.0;
        for (n, v) in &parts {
            match (n, v) {
                (3, Wire::Bytes(b)) => keys.push(text(b)),
                (4, Wire::Bytes(b)) => values.push(fields(b).into_iter().find_map(|f| match f {
                    (1, Wire::Bytes(s)) => Some(text(s)),
                    _ => None,
                })),
                (5, Wire::Int(e)) => extent = *e as f64,
                _ => {}
            }
        }
        for (n, v) in &parts {
            let (2, Wire::Bytes(feature)) = (n, v) else {
                continue;
            };
            let (mut tags, mut shape, mut kind) = (Vec::new(), Vec::new(), 0);
            for f in fields(feature) {
                match f {
                    (2, Wire::Bytes(b)) => tags = packed(b),
                    (3, Wire::Int(k)) => kind = k,
                    (4, Wire::Bytes(b)) => shape = packed(b),
                    _ => {}
                }
            }
            let prop = |want: &str| {
                tags.chunks(2).find_map(|pair| {
                    let key = keys.get(usize::try_from(*pair.first()?).ok()?)?;
                    let value = values.get(usize::try_from(*pair.get(1)?).ok()?)?;
                    (key == want).then(|| value.clone()).flatten()
                })
            };
            let from = prop("@geometry_source").unwrap_or_default();
            if kind != 3 || from.is_empty() || from == "OpenStreetMap" {
                continue;
            }
            let mut pts: Vec<[f64; 2]> = first_ring(&shape)
                .iter()
                .map(|p| {
                    let (fx, fy) = (
                        (f64::from(tx) + p[0] / extent) / world,
                        (f64::from(ty) + p[1] / extent) / world,
                    );
                    let lat = (std::f64::consts::PI * (1.0 - 2.0 * fy))
                        .sinh()
                        .atan()
                        .to_degrees();
                    let (e, n) = project(lat0, lon0, lat, fx * 360.0 - 180.0);
                    [e, n]
                })
                .collect();
            pts.dedup();
            if pts.len() >= 3 {
                out.push(json!({"id": prop("id"), "pts": pts, "from": from}));
            }
        }
    }
    out
}

/// The corners of an outline in a scene file.
///
/// # Complexity
/// O(n).
fn outline(b: &Value) -> Vec<[f64; 2]> {
    b.get("pts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| Some([p.get(0)?.as_f64()?, p.get(1)?.as_f64()?]))
        .collect()
}

/// The box around an outline and its middle: (low, high, middle).
///
/// # Complexity
/// O(n).
fn bounds(pts: &[[f64; 2]]) -> ([f64; 2], [f64; 2], [f64; 2]) {
    let mut low = [f64::INFINITY; 2];
    let mut high = [f64::NEG_INFINITY; 2];
    let mut sum = [0.0; 2];
    for p in pts {
        low = [low[0].min(p[0]), low[1].min(p[1])];
        high = [high[0].max(p[0]), high[1].max(p[1])];
        sum = [sum[0] + p[0], sum[1] + p[1]];
    }
    let n = pts.len().max(1) as f64;
    (low, high, [sum[0] / n, sum[1] / n])
}

/// True when `p` is inside the outline.
///
/// # Complexity
/// O(n).
fn inside(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let mut odd = false;
    for (i, a) in poly.iter().enumerate() {
        let Some(b) = poly.get((i + 1) % poly.len()) else {
            continue;
        };
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            odd = !odd;
        }
    }
    odd
}

/// Things bucketed by the grid square they are in.
type Buckets<T> = std::collections::HashMap<(i64, i64), Vec<T>>;

/// Adds to a scene the `found` outlines that stand within `radius` metres of the centre on
/// ground no building of the scene covers (neither middle inside the other, boxes apart),
/// off every road, each once. They become low houses of a steady guessed height. Returns
/// how many were added.
///
/// # Complexity
/// O(F * (K + R)) for F found outlines, K buildings and R road points near each: the
/// buildings are bucketed in a grid, so each outline meets only its neighbours.
pub fn add_missing(scene: &mut Value, found: &[Value], radius: f64) -> usize {
    const CELL: f64 = 40.0;
    let cell = |p: [f64; 2]| ((p[0] / CELL).floor() as i64, (p[1] / CELL).floor() as i64);
    let mut grid: std::collections::HashMap<(i64, i64), Vec<Vec<[f64; 2]>>> =
        std::collections::HashMap::new();
    let put = |grid: &mut std::collections::HashMap<_, Vec<Vec<[f64; 2]>>>, pts: &[[f64; 2]]| {
        let (low, high, _) = bounds(pts);
        let (a, b) = (cell(low), cell(high));
        for cx in a.0..=b.0.min(a.0 + 50) {
            for cy in a.1..=b.1.min(a.1 + 50) {
                grid.entry((cx, cy)).or_default().push(pts.to_vec());
            }
        }
    };
    for b in scene
        .get("buildings")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        put(&mut grid, &outline(b));
    }
    // Road centre lines with their half widths, bucketed the same way.
    let mut roads: Buckets<([f64; 2], f64)> = std::collections::HashMap::new();
    for r in scene
        .get("roads")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let half = r.get("w").and_then(Value::as_f64).unwrap_or(5.0) / 2.0;
        for p in outline(r) {
            roads.entry(cell(p)).or_default().push((p, half));
        }
    }
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut fresh = Vec::new();
    for (i, f) in found.iter().enumerate() {
        let pts = outline(f);
        let (low, high, mid) = bounds(&pts);
        let id = f.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
        let big = (high[0] - low[0]).max(high[1] - low[1]);
        if pts.len() < 3
            || mid[0].hypot(mid[1]) > radius
            || !(2.0..=150.0).contains(&big)
            || (!id.is_empty() && !seen.insert(id))
        {
            continue;
        }
        let home = cell(mid);
        let near = |dx: i64, dy: i64| (home.0 + dx, home.1 + dy);
        let taken = (-1..=1).any(|dx| {
            (-1..=1).any(|dy| {
                grid.get(&near(dx, dy)).is_some_and(|there| {
                    there.iter().any(|other| {
                        let (l, h, m) = bounds(other);
                        let apart =
                            high[0] < l[0] || h[0] < low[0] || high[1] < l[1] || h[1] < low[1];
                        !apart
                            && (inside(mid, other)
                                || inside(m, &pts)
                                || pts.iter().any(|p| inside(*p, other)))
                    })
                })
            })
        });
        let on_road = (-1..=1).any(|dx| {
            (-1..=1).any(|dy| {
                roads.get(&near(dx, dy)).is_some_and(|there| {
                    there.iter().any(|(p, half)| {
                        inside(*p, &pts)
                            || pts.iter().any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < *half)
                    })
                })
            })
        });
        if taken || on_road {
            continue;
        }
        put(&mut grid, &pts);
        let h = 4.5 + (i % 7) as f64 * 0.5;
        fresh.push(json!({"pts": pts, "h": h, "h_src": "guess", "name": null,
            "src": f.get("from")}));
    }
    let added = fresh.len();
    if let Some(all) = scene.get_mut("buildings").and_then(Value::as_array_mut) {
        all.extend(fresh);
    }
    if let (true, Some(fields)) = (added > 0, scene.as_object_mut()) {
        fields.insert("extra_credit".to_owned(), json!(CREDIT));
    }
    added
}

/// The machine-found outlines around the centre of a scene out to `radius` metres, from the
/// cache or the building tiles of the newest Overture release (then cached).
///
/// # Complexity
/// O(bytes of at most four tiles), plus the network the first time.
pub fn found(
    scene: &Value,
    radius: f64,
    cache: &Path,
    get: &mut FetchRange<'_>,
) -> Result<Vec<Value>, String> {
    let part = |key: &str| scene.pointer(key).and_then(Value::as_f64);
    let (Some(lat0), Some(lon0)) = (part("/origin/lat"), part("/origin/lon")) else {
        return Err("the scene has no origin".to_owned());
    };
    let key = format!("overture buildings {lat0:.5} {lon0:.5} {radius:.0}");
    let file = cache.join(format!("{}.json", sha1_hex(key.as_bytes())));
    if let Some(kept) = fs::read_to_string(&file)
        .ok()
        .and_then(|text| serde_json::from_str::<Vec<Value>>(&text).ok())
    {
        return Ok(kept);
    }
    let catalog: Value = serde_json::from_slice(&get(CATALOG, 0, 0)?)
        .map_err(|e| format!("overture releases: {e}"))?;
    let release = catalog
        .get("latest")
        .and_then(Value::as_str)
        .filter(|r| {
            r.chars()
                .all(|c| c.is_ascii_digit() || c == '-' || c == '.')
        })
        .ok_or("overture releases: no latest release")?;
    let url = format!("{TILES}/{release}/buildings.pmtiles");
    let zoom = 14u8;
    let per_lat = 111_320.0;
    let per_lon = per_lat * lat0.to_radians().cos().max(0.01);
    let mut tiles: Vec<(u32, u32)> = Vec::new();
    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let (x, y, _, _) = crate::terrain::tile_of(
            lat0 + sy * radius / per_lat,
            lon0 + sx * radius / per_lon,
            u32::from(zoom),
        );
        if !tiles.contains(&(x, y)) {
            tiles.push((x, y));
        }
    }
    let mut all = Vec::new();
    for (x, y) in tiles {
        if let Some(bytes) = tile(&url, zoom, x, y, get)? {
            all.extend(machine_buildings(&bytes, (zoom, x, y), lat0, lon0));
        }
    }
    // Only what can be used is kept: the outlines near the film area.
    all.retain(|f| {
        let (_, _, mid) = bounds(&outline(f));
        mid[0].hypot(mid[1]) <= radius * 1.5
    });
    fs::create_dir_all(cache).map_err(|e| format!("{}: {e}", cache.display()))?;
    let text = serde_json::to_string(&all).map_err(|e| e.to_string())?;
    fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn put_varint(out: &mut Vec<u8>, mut v: u64) {
        while v >= 0x80 {
            out.push((v & 0x7f) as u8 | 0x80);
            v >>= 7;
        }
        out.push(v as u8);
    }

    fn bytes_field(out: &mut Vec<u8>, number: u64, body: &[u8]) {
        put_varint(out, number << 3 | 2);
        put_varint(out, body.len() as u64);
        out.extend_from_slice(body);
    }

    fn int_field(out: &mut Vec<u8>, number: u64, v: u64) {
        put_varint(out, number << 3);
        put_varint(out, v);
    }

    fn zig(v: i64) -> u64 {
        ((v << 1) ^ (v >> 63)) as u64
    }

    fn gz(b: &[u8]) -> Vec<u8> {
        let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        e.write_all(b).expect("gzip");
        e.finish().expect("gzip")
    }

    /// A vector tile with one square building per source, each 100 tile units wide.
    fn tile_with(sources: &[&str]) -> Vec<u8> {
        let mut layer = Vec::new();
        bytes_field(&mut layer, 1, b"building");
        for (i, _) in sources.iter().enumerate() {
            let mut shape = Vec::new();
            let x0 = 1000 + 400 * i as i64;
            for v in [
                9,
                zig(x0),
                zig(2000),
                26,
                zig(100),
                0,
                0,
                zig(100),
                zig(-100),
                0,
                15,
            ] {
                put_varint(&mut shape, v);
            }
            let mut tags = Vec::new();
            for v in [0, i as u64] {
                put_varint(&mut tags, v);
            }
            let mut feature = Vec::new();
            bytes_field(&mut feature, 2, &tags);
            int_field(&mut feature, 3, 3);
            bytes_field(&mut feature, 4, &shape);
            bytes_field(&mut layer, 2, &feature);
        }
        bytes_field(&mut layer, 3, b"@geometry_source");
        for s in sources {
            let mut value = Vec::new();
            bytes_field(&mut value, 1, s.as_bytes());
            bytes_field(&mut layer, 4, &value);
        }
        int_field(&mut layer, 5, 4096);
        let mut tile = Vec::new();
        bytes_field(&mut tile, 3, &layer);
        tile
    }

    #[test]
    fn tile_ids_follow_the_pmtiles_rule() {
        assert_eq!(tile_id(0, 0, 0), 0);
        assert_eq!(tile_id(1, 0, 0), 1);
        assert_eq!(tile_id(1, 0, 1), 2);
        assert_eq!(tile_id(1, 1, 1), 3);
        assert_eq!(tile_id(1, 1, 0), 4);
        assert_eq!(tile_id(2, 0, 0), 5);
    }

    #[test]
    fn a_directory_is_read_with_its_running_offsets() {
        let mut b = Vec::new();
        for v in [3, 5, 2, 10, 1, 1, 0, 100, 200, 300, 1, 0, 7] {
            put_varint(&mut b, v);
        }
        let list = entries(&b).expect("entries");
        let e = |id, run, len, offset| Entry {
            id,
            run,
            len,
            offset,
        };
        assert_eq!(
            list,
            vec![e(5, 1, 100, 0), e(7, 1, 200, 100), e(17, 0, 300, 6)]
        );
        assert_eq!(entries(&[200]), None, "a cut directory is not read");
    }

    #[test]
    fn only_machine_found_outlines_are_taken_from_a_tile() {
        let tile = tile_with(&["OpenStreetMap", "Google Open Buildings"]);
        // Tile 14/8192/8192 starts at latitude 0, longitude 0.
        let got = machine_buildings(&tile, (14, 8192, 8192), 0.0, 0.0);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0]["from"], "Google Open Buildings");
        let pts = outline(&got[0]);
        assert_eq!(pts.len(), 4);
        // One tile is 40 075 km / 16 384 wide, a unit 1/4096 of that: 1400 units east.
        let unit = 40_075_016.0 / 16_384.0 / 4096.0;
        assert!((pts[0][0] - 1400.0 * unit).abs() < 2.0, "{:?}", pts[0]);
        assert!((pts[0][1] + 2000.0 * unit).abs() < 2.0, "{:?}", pts[0]);
        assert!(machine_buildings(b"\xff\xff\xff", (14, 0, 0), 0.0, 0.0).is_empty());
    }

    #[test]
    fn a_tile_is_found_through_the_root_and_a_leaf() {
        let payload = gz(b"the tile");
        let mut leaf = Vec::new();
        for v in [1, tile_id(14, 3, 4), 1, payload.len() as u64, 1] {
            put_varint(&mut leaf, v);
        }
        let leaf = gz(&leaf);
        let mut root = Vec::new();
        for v in [1, 0, 0, leaf.len() as u64, 1] {
            put_varint(&mut root, v);
        }
        let root = gz(&root);
        let mut file = vec![0u8; 127];
        file[..7].copy_from_slice(b"PMTiles");
        file[7] = 3;
        let (leaves, data) = (
            127 + root.len() as u64,
            127 + (root.len() + leaf.len()) as u64,
        );
        file[8..16].copy_from_slice(&127u64.to_le_bytes());
        file[16..24].copy_from_slice(&(root.len() as u64).to_le_bytes());
        file[40..48].copy_from_slice(&leaves.to_le_bytes());
        file[56..64].copy_from_slice(&data.to_le_bytes());
        (file[97], file[98], file[101]) = (2, 2, 14);
        file.extend(&root);
        file.extend(&leaf);
        file.extend(&payload);
        let mut calls = 0;
        let mut get = |_: &str, at: u64, len: u64| {
            calls += 1;
            Ok(file[at as usize..(at + len) as usize].to_vec())
        };
        assert_eq!(
            tile("u", 14, 3, 4, &mut get),
            Ok(Some(b"the tile".to_vec()))
        );
        assert_eq!(tile("u", 14, 9, 9, &mut get), Ok(None));
        assert!(calls <= 8, "{calls}");
        assert!(header(b"PMTiles\x02").is_err());
    }

    #[test]
    fn only_outlines_on_empty_ground_are_added_once() {
        let square = |x: f64, y: f64, id: &str| {
            json!({"id": id, "from": "Microsoft ML Buildings",
                "pts": [[x, y], [x + 8.0, y], [x + 8.0, y + 8.0], [x, y + 8.0]]})
        };
        let mut scene = json!({
            "buildings": [{"pts": [[0, 0], [20, 0], [20, 20], [0, 20]], "h": 9.0}],
            "roads": [{"w": 6.0, "pts": [[-100, 50], [0, 50], [100, 50]]}]});
        let found = vec![
            square(5.0, 5.0, "on the mapped building"),
            square(40.0, 0.0, "free"),
            square(40.0, 0.0, "free"),
            square(42.0, 2.0, "over the one just added"),
            square(-4.0, 46.0, "on the road"),
            square(900.0, 0.0, "too far"),
        ];
        assert_eq!(add_missing(&mut scene, &found, 350.0), 1);
        let all = scene["buildings"].as_array().expect("buildings");
        assert_eq!(all.len(), 2);
        assert_eq!(all[1]["src"], "Microsoft ML Buildings");
        assert_eq!(all[1]["h_src"], "guess");
        assert!(scene["extra_credit"].is_string());
    }
}
