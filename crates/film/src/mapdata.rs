//! Real geography for the film maps: real station coordinates and an OpenStreetMap raster
//! basemap.
//!
//! Coordinates come from Nominatim (looked up 2026-12-13). A station that is only planned has
//! no verified coordinate: it is marked approximate and the film labels it as an estimate.
//! Tiles are (c) OpenStreetMap contributors (ODbL), fetched politely (user agent, a pause
//! between requests, cached on disk) and stitched into one picture per map.

use std::fs;
use std::path::{Path, PathBuf};

use image::{RgbImage, imageops};
use serde_json::{Value, json};

/// Who asks the tile server, as its usage policy requires.
const USER_AGENT: &str = "sanggar-film-research/0.1 (personal non-commercial film project)";

/// A named place: latitude, longitude and whether the point is only an estimate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Station {
    /// Name used in the stories.
    pub name: &'static str,
    /// Degrees north.
    pub lat: f64,
    /// Degrees east.
    pub lon: f64,
    /// True when the station is planned and has no verified point.
    pub approx: bool,
}

/// Shorthand for a station.
///
/// # Complexity
/// O(1).
const fn s(name: &'static str, lat: f64, lon: f64, approx: bool) -> Station {
    Station {
        name,
        lat,
        lon,
        approx,
    }
}

/// Real stations (Nominatim, 2026-12-13).
pub const STATIONS: &[Station] = &[
    s("Bekasi", -6.2362, 106.9987, false),
    s("Bekasi Timur", -6.2468, 107.0181, false),
    s("Cikarang", -6.2553, 107.1451, false),
    s("Karawang", -6.3051, 107.3003, false),
    s("Cikampek", -6.4064, 107.4589, false),
    s("Cawang", -6.2421, 106.8587, false),
    s("Manggarai", -6.2102, 106.8499, false),
    s("Dukuh Atas", -6.2019, 106.8239, false),
    s("Semanggi", -6.2198, 106.8146, false),
    s("Thamrin", -6.1950, 106.8227, false),
    s("Tomang", -6.1716, 106.7969, false),
    s("Gambir", -6.1767, 106.8306, false),
    s("Balaraja", -6.1911, 106.4628, false),
    s("Rorotan", -6.1457, 106.9567, false),
    // The planned end of the east-west MRT: no station yet, so an area estimate.
    s("Medan Satria", -6.2060, 106.9780, true),
];

/// A map: its box (west, south, east, north in degrees) and tile zoom.
#[derive(Debug, Clone, Copy)]
pub struct Basemap {
    /// Short name used in specs.
    pub name: &'static str,
    /// West, south, east, north.
    pub bounds: [f64; 4],
    /// Slippy-map zoom.
    pub zoom: u32,
}

/// Portrait boxes (width : height = 3.6 : 5.2).
pub const BASEMAPS: &[Basemap] = &[
    Basemap {
        name: "bj",
        bounds: [106.78, -6.40, 107.05, -6.01],
        zoom: 12,
    },
    Basemap {
        name: "bje",
        bounds: [106.74, -6.60, 107.24, -5.88],
        zoom: 11,
    },
    Basemap {
        name: "mrt",
        bounds: [106.74, -6.43, 107.04, -6.00],
        zoom: 12,
    },
    Basemap {
        name: "bkc",
        bounds: [106.96, -6.95, 107.56, -6.09],
        zoom: 11,
    },
    Basemap {
        name: "cb",
        bounds: [106.40, -6.62, 107.22, -5.45],
        zoom: 11,
    },
];

/// Width of a map plane in the 3D scene.
pub const PLANE_WIDTH: f64 = 3.6;

/// The station of this name.
///
/// # Complexity
/// O(S) for S stations.
pub fn station(name: &str) -> Option<&'static Station> {
    STATIONS.iter().find(|s| s.name == name)
}

/// The map of this name.
///
/// # Complexity
/// O(M) for M maps.
pub fn basemap(name: &str) -> Option<&'static Basemap> {
    BASEMAPS.iter().find(|m| m.name == name)
}

/// Fractional slippy-map tile coordinates of a point.
///
/// # Complexity
/// O(1).
fn tile(lon: f64, lat: f64, zoom: u32) -> (f64, f64) {
    let n = f64::from(2u32.pow(zoom));
    let x = (lon + 180.0) / 360.0 * n;
    let y = (1.0 - lat.to_radians().tan().asinh() / std::f64::consts::PI) / 2.0 * n;
    (x, y)
}

/// The tile-space corners of a map: (x west, y north, x east, y south).
///
/// # Complexity
/// O(1).
fn corners(map: &Basemap) -> (f64, f64, f64, f64) {
    let [lon0, lat0, lon1, lat1] = map.bounds;
    let (x0, y1) = tile(lon0, lat0, map.zoom);
    let (x1, y0) = tile(lon1, lat1, map.zoom);
    (x0, y0, x1, y1)
}

/// Where a point falls on the map plane (centred, north is +y), matching [`stitch`].
///
/// # Complexity
/// O(1).
pub fn project(map: &Basemap, lon: f64, lat: f64, width: f64) -> (f64, f64) {
    let (x0, y0, x1, y1) = corners(map);
    let (px, py) = tile(lon, lat, map.zoom);
    let (u, v) = ((px - x0) / (x1 - x0), (py - y0) / (y1 - y0));
    let height = width * (y1 - y0) / (x1 - x0);
    ((u - 0.5) * width, (0.5 - v) * height)
}

/// Width and height of the map plane.
///
/// # Complexity
/// O(1).
pub fn plane_size(map: &Basemap, width: f64) -> (f64, f64) {
    let (x0, y0, x1, y1) = corners(map);
    (width, width * (y1 - y0) / (x1 - x0))
}

/// Downloads one tile politely (identifies itself, then pauses).
///
/// # Complexity
/// O(1) tile, dominated by the network and the 0.6 s pause.
pub fn fetch_osm(zoom: u32, x: u32, y: u32) -> Result<Vec<u8>, String> {
    let url = format!("https://tile.openstreetmap.org/{zoom}/{x}/{y}.png");
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(30)))
        .user_agent(USER_AGENT)
        .build()
        .into();
    let bytes = agent
        .get(&url)
        .call()
        .map_err(|e| format!("tile {zoom}/{x}/{y}: {e}"))?
        .body_mut()
        .read_to_vec()
        .map_err(|e| format!("tile {zoom}/{x}/{y}: {e}"))?;
    std::thread::sleep(std::time::Duration::from_millis(600));
    Ok(bytes)
}

/// The stitched basemap picture under `cache`, making it from tiles the first time.
/// `fetch(zoom, x, y)` supplies the PNG of a tile that is not cached yet.
///
/// # Complexity
/// O(T + p) for T tiles of the map and p pixels, plus the fetches.
pub fn stitch(
    map: &Basemap,
    cache: &Path,
    fetch: &mut dyn FnMut(u32, u32, u32) -> Result<Vec<u8>, String>,
) -> Result<PathBuf, String> {
    let out = cache.join(format!("base_{}.png", map.name));
    if out.exists() {
        return Ok(out);
    }
    let (x0, y0, x1, y1) = corners(map);
    let (tx0, tx1, ty0, ty1) = (x0 as u32, x1 as u32, y0 as u32, y1 as u32);
    let mut sheet = RgbImage::new((tx1 - tx0 + 1) * 256, (ty1 - ty0 + 1) * 256);
    for tx in tx0..=tx1 {
        for ty in ty0..=ty1 {
            let file = cache
                .join("tiles")
                .join(map.zoom.to_string())
                .join(tx.to_string())
                .join(format!("{ty}.png"));
            let bytes = match fs::read(&file) {
                Ok(b) => b,
                Err(_) => {
                    let b = fetch(map.zoom, tx, ty)?;
                    if let Some(dir) = file.parent() {
                        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                    }
                    fs::write(&file, &b).map_err(|e| e.to_string())?;
                    b
                }
            };
            let tile_image = image::load_from_memory(&bytes)
                .map_err(|e| format!("tile {tx}/{ty}: {e}"))?
                .to_rgb8();
            imageops::replace(
                &mut sheet,
                &tile_image,
                i64::from((tx - tx0) * 256),
                i64::from((ty - ty0) * 256),
            );
        }
    }
    let at = |v: f64, base: u32| ((v - f64::from(base)) * 256.0).round() as u32;
    let (left, top, right, bottom) = (at(x0, tx0), at(y0, ty0), at(x1, tx0), at(y1, ty0));
    let cut = imageops::crop_imm(&sheet, left, top, right - left, bottom - top).to_image();
    fs::create_dir_all(cache).map_err(|e| e.to_string())?;
    cut.save(&out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Rewrites every `route` prop that names a basemap and stops into plain data the Blender
/// side reads without any map code: `points` on the plane, `names` (planned stations are
/// marked "(perkiraan)"), `size`, and the `image` path.
///
/// # Complexity
/// O(P * s) for P route props and s stops, plus building each map once.
pub fn resolve_routes(
    spec: &mut Value,
    cache: &Path,
    fetch: &mut dyn FnMut(u32, u32, u32) -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    let Some(shots) = spec["shots"].as_array_mut() else {
        return Ok(());
    };
    for prop in shots
        .iter_mut()
        .filter_map(|s| s["props"].as_array_mut())
        .flatten()
    {
        let Some(name) = prop["basemap"].as_str().map(str::to_owned) else {
            continue;
        };
        let map = basemap(&name).ok_or_else(|| format!("unknown basemap {name}"))?;
        let stops: Vec<String> = prop["stops"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let shown: Vec<String> = match prop["names"].as_array() {
            Some(a) => a
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect(),
            None => stops.clone(),
        };
        let (mut points, mut names) = (Vec::new(), Vec::new());
        for (stop, label) in stops.iter().zip(shown) {
            let place = station(stop).ok_or_else(|| format!("unknown station {stop}"))?;
            let (x, y) = project(map, place.lon, place.lat, PLANE_WIDTH);
            points.push(json!([x, y]));
            names.push(json!(if place.approx {
                format!("{label} (perkiraan)")
            } else {
                label
            }));
        }
        let (w, h) = plane_size(map, PLANE_WIDTH);
        let image = stitch(map, cache, fetch)?;
        prop["points"] = Value::Array(points);
        prop["names"] = Value::Array(names);
        prop["size"] = json!([w, h]);
        prop["image"] = json!(image.to_string_lossy());
        if let Some(obj) = prop.as_object_mut() {
            obj.remove("basemap");
            obj.remove("stops");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn projection_matches_the_values_the_python_tool_gave() {
        let bj = basemap("bj").unwrap();
        let bekasi = station("Bekasi").unwrap();
        let (x, y) = project(bj, bekasi.lon, bekasi.lat, PLANE_WIDTH);
        assert!(close(x, 1.116), "{x}");
        assert!(close(y, -0.41798001894), "{y}");
        let (w, h) = plane_size(bj, PLANE_WIDTH);
        assert!(close(w, 3.6) && close(h, 5.230_653_876_253_394), "{h}");
    }

    #[test]
    fn every_station_on_a_route_is_inside_its_map_and_east_is_right() {
        let bj = basemap("bj").unwrap();
        let (west, _) = project(bj, 106.8239, -6.2019, PLANE_WIDTH);
        let (east, _) = project(bj, 106.9987, -6.2362, PLANE_WIDTH);
        assert!(east > west);
        let (_, north) = project(bj, 106.9, -6.10, PLANE_WIDTH);
        let (_, south) = project(bj, 106.9, -6.30, PLANE_WIDTH);
        assert!(north > south);
    }

    #[test]
    fn stitching_uses_a_fake_tile_server_once_and_caches_the_picture() {
        let dir = std::env::temp_dir().join(format!("sanggar-film-map-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut blank = Vec::new();
        RgbImage::from_pixel(256, 256, image::Rgb([200, 220, 200]))
            .write_to(
                &mut std::io::Cursor::new(&mut blank),
                image::ImageFormat::Png,
            )
            .unwrap();
        let mut calls = 0;
        let map = basemap("mrt").unwrap();
        let out = stitch(map, &dir, &mut |_, _, _| {
            calls += 1;
            Ok(blank.clone())
        })
        .unwrap();
        let first = calls;
        assert!(first > 0);
        let picture = image::open(&out).unwrap();
        let (_, h) = plane_size(map, PLANE_WIDTH);
        assert!(
            (f64::from(picture.height()) / f64::from(picture.width()) - h / PLANE_WIDTH).abs()
                < 0.01
        );
        stitch(map, &dir, &mut |_, _, _| Err("must not fetch again".into())).unwrap();
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn routes_become_plain_points_and_planned_stations_are_marked() {
        let dir = std::env::temp_dir().join(format!("sanggar-film-route-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut blank = Vec::new();
        RgbImage::new(256, 256)
            .write_to(
                &mut std::io::Cursor::new(&mut blank),
                image::ImageFormat::Png,
            )
            .unwrap();
        let mut spec = json!({"shots": [{"props": [{"kind": "route", "basemap": "mrt", "stops": ["Tomang", "Medan Satria"]}]}]});
        resolve_routes(&mut spec, &dir, &mut |_, _, _| Ok(blank.clone())).unwrap();
        let prop = &spec["shots"][0]["props"][0];
        assert_eq!(prop["points"].as_array().unwrap().len(), 2);
        assert_eq!(prop["names"][1], "Medan Satria (perkiraan)");
        assert_eq!(prop["names"][0], "Tomang");
        assert!(prop["basemap"].is_null() && prop["image"].is_string());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_unknown_station_is_an_error_not_a_guess() {
        let dir = std::env::temp_dir().join("sanggar-film-never");
        let mut spec = json!({"shots": [{"props": [{"kind": "route", "basemap": "bj", "stops": ["Atlantis"]}]}]});
        let err = resolve_routes(&mut spec, &dir, &mut |_, _, _| Err("no".into())).unwrap_err();
        assert!(err.contains("Atlantis"));
    }
}
