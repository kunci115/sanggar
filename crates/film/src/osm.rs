//! Real places for the 3D scenes: a place named in the spec is looked up (Nominatim), its
//! buildings, roads, rails and water are downloaded (Overpass) and turned into a small
//! scene file in metres that Blender builds. Data are (c) OpenStreetMap contributors (ODbL):
//! every film that uses them must credit that. Requests identify the program, pause between
//! calls and are cached on disk, so a film that is made twice downloads once.

use std::fs;
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

use crate::sha1::sha1_hex;

/// Who asks the OpenStreetMap servers, as their usage policies require.
const USER_AGENT: &str = "sanggar-film-research/0.1 (personal non-commercial film project)";
/// Pause after every network call (Nominatim allows one request a second).
const PAUSE_MS: u64 = 1100;
/// Public Overpass servers, tried in turn when one is busy.
const OVERPASS: [&str; 3] = [
    "https://overpass-api.de/api/interpreter",
    "https://overpass.kumi.systems/api/interpreter",
    "https://maps.mail.ru/osm/tools/overpass/api/interpreter",
];
/// Metres in one degree of latitude.
const M_PER_DEG: f64 = 111_320.0;

/// One network call: a URL and, for a POST, the form body.
pub type Fetch<'a> = dyn FnMut(&str, Option<&str>) -> Result<String, String> + 'a;

/// The real network call: GET, or POST of `data=<body>`, politely.
///
/// # Complexity
/// O(1) call, dominated by the network and the pause.
pub fn http(url: &str, form: Option<&str>) -> Result<String, String> {
    let first = http_once(url, form);
    if first.as_ref().is_err_and(|e| busy(e)) {
        std::thread::sleep(Duration::from_secs(8));
        return http_once(url, form);
    }
    first
}

/// True when an error says the server was busy (worth one more try), not that the request
/// was wrong.
///
/// # Complexity
/// O(n) in the message.
fn busy(error: &str) -> bool {
    ["429", "502", "503", "504", "timeout", "timed out"]
        .iter()
        .any(|sign| error.contains(sign))
}

/// One try of [`http`].
///
/// # Complexity
/// O(1) call, dominated by the network and the pause.
fn http_once(url: &str, form: Option<&str>) -> Result<String, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .user_agent(USER_AGENT)
        .build()
        .into();
    let mut reply = match form {
        Some(body) => agent.post(url).send_form([("data", body)]),
        None => agent.get(url).call(),
    }
    .map_err(|e| format!("{url}: {e}"))?;
    let text = reply
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("{url}: {e}"))?;
    std::thread::sleep(Duration::from_millis(PAUSE_MS));
    Ok(text)
}

/// The Nominatim search URL for a place name.
///
/// # Complexity
/// O(n) in the query length.
pub fn geocode_url(query: &str) -> String {
    let safe: String = query
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "-._~".contains(c) {
                c.to_string()
            } else {
                c.to_string()
                    .bytes()
                    .map(|b| format!("%{b:02X}"))
                    .collect::<String>()
            }
        })
        .collect();
    format!("https://nominatim.openstreetmap.org/search?q={safe}&format=json&limit=5")
}

/// The wordings to try for a place name, most specific first: Nominatim answers nothing for a
/// long compound name ("MRT Dukuh Atas BNI Jakarta") but finds the short one.
///
/// # Complexity
/// O(w^2) for w words.
pub fn query_variants(query: &str) -> Vec<String> {
    const GENERIC: [&str; 12] = [
        "perumahan",
        "perum",
        "komplek",
        "kompleks",
        "jalan",
        "jl",
        "gang",
        "pasar",
        "desa",
        "kampung",
        "taman",
        "gedung",
    ];
    const FILLER: [&str; 6] = ["mrt", "lrt", "stasiun", "station", "kota", "jakarta"];
    let head = query.split(',').next().unwrap_or(query).trim();
    let words: Vec<&str> = head.split_whitespace().collect();
    let core: Vec<&str> = words
        .iter()
        .copied()
        .filter(|w| !FILLER.contains(&w.to_lowercase().as_str()))
        .collect();
    let mut all = vec![query.trim().to_owned()];
    // With the city kept: shorter from the end, then without the leading word or two (a
    // generic one such as "Perumahan" often is not in the map's name).
    // The district goes along first ("Sukmajaya, Depok"): a city name alone can be a
    // district elsewhere, as Depok is in Sleman.
    let parts = parts_of(query);
    let mut tails = vec![parts.join(", ")];
    tails.extend(parts.last().cloned());
    tails.dedup();
    for tail in tails.iter().filter(|t| !t.is_empty()) {
        let joined = |from: usize, to: usize| {
            let part: Vec<&str> = core.iter().skip(from).take(to - from).copied().collect();
            format!("{}, {tail}", part.join(" "))
        };
        // Longest first; a generic first word ("Perumahan") is dropped before it is kept,
        // and never stands alone: "Perumahan, Depok" is any estate of the city.
        let generic = core
            .first()
            .is_some_and(|w| GENERIC.contains(&w.to_lowercase().as_str()));
        let starts: &[usize] = if generic { &[1, 2, 0] } else { &[0, 1, 2] };
        for len in (1..=core.len()).rev() {
            for from in starts.iter().copied().filter(|f| f + len <= core.len()) {
                if len > 1 || core.len() == 1 || (from > 0 && !generic) {
                    all.push(joined(from, from + len));
                }
            }
        }
    }
    all.extend([head.to_owned(), core.join(" ")]);
    for n in (2..core.len()).rev() {
        all.push(core.iter().take(n).copied().collect::<Vec<_>>().join(" "));
    }
    let mut seen = Vec::new();
    for q in all {
        if !q.is_empty() && !seen.contains(&q) {
            seen.push(q);
        }
    }
    seen
}

/// The city of a place name written as "place, district, city": its last part, when there is
/// more than one.
///
/// # Complexity
/// O(n).
pub fn city_of(query: &str) -> Option<String> {
    let mut parts = query.split(',').map(str::trim).filter(|p| !p.is_empty());
    let (first, last) = (parts.next()?, parts.next_back()?);
    (first != last).then(|| last.to_owned())
}

/// The parts of a place name after its first: "place, district, city" gives the district
/// and the city.
///
/// # Complexity
/// O(n).
pub fn parts_of(query: &str) -> Vec<String> {
    query
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .skip(1)
        .map(str::to_owned)
        .collect()
}

/// How many of the asked parts (district, city) a found place names.
///
/// # Complexity
/// O(p * n).
pub fn parts_named(found: &str, parts: &[String]) -> usize {
    let found = found.to_lowercase();
    parts
        .iter()
        .filter(|p| found.contains(&p.to_lowercase()))
        .count()
}

/// True when a found place is in the city that was asked for (or none was): a shortened name
/// must never move a film to a namesake in another city.
///
/// # Complexity
/// O(n) in the name.
pub fn in_city(found: &str, city: Option<&str>) -> bool {
    city.is_none_or(|c| found.to_lowercase().contains(&c.to_lowercase()))
}

/// The best hit of a Nominatim answer: a railway station if there is one (a name like
/// "Dukuh Atas MRT" otherwise lands on a coffee shop), else the first hit.
///
/// # Complexity
/// O(h) for h hits.
pub fn pick_place(hits: &Value) -> Result<(f64, f64, String), String> {
    let list = hits.as_array().ok_or("geocoder answer is not a list")?;
    let station = list
        .iter()
        .find(|h| h["class"] == "railway" || h["type"] == "station");
    let hit = station
        .or_else(|| list.first())
        .ok_or("the place was not found")?;
    let num = |k: &str| hit[k].as_str().and_then(|s| s.parse::<f64>().ok());
    let (lat, lon) = num("lat").zip(num("lon")).ok_or("hit has no coordinates")?;
    let name = hit["display_name"].as_str().unwrap_or("").to_owned();
    Ok((lat, lon, name))
}

/// The Overpass query for ways around a point, with their geometry.
///
/// # Complexity
/// O(1).
pub fn overpass_ql(lat: f64, lon: f64, radius_m: f64) -> String {
    let dlat = radius_m / M_PER_DEG;
    let dlon = radius_m / (M_PER_DEG * lat.to_radians().cos());
    let bbox = format!(
        "{:.5},{:.5},{:.5},{:.5}",
        lat - dlat,
        lon - dlon,
        lat + dlat,
        lon + dlon
    );
    let kinds = ["building", "highway", "railway", "waterway"];
    let ways: String = kinds
        .iter()
        .map(|k| format!("way[\"{k}\"]({bbox});"))
        .collect();
    let nodes = [
        ("highway", "crossing"),
        ("highway", "bus_stop"),
        ("highway", "traffic_signals"),
        ("highway", "street_lamp"),
        ("railway", "subway_entrance"),
        ("natural", "tree"),
    ];
    let points: String = nodes
        .iter()
        .map(|(k, v)| format!("node[\"{k}\"=\"{v}\"]({bbox});"))
        .collect();
    let green = format!(
        "way[\"leisure\"]({bbox});way[\"landuse\"]({bbox});way[\"natural\"~\"^(wood|scrub|grassland)$\"]({bbox});"
    );
    format!(
        "[out:json][timeout:120];({ways}{points}{green}way[\"natural\"=\"water\"]({bbox}););out geom tags;"
    )
}

/// Local metres east and north of the origin (a flat approximation, fine for a few km).
///
/// # Complexity
/// O(1).
pub fn project(lat0: f64, lon0: f64, lat: f64, lon: f64) -> (f64, f64) {
    let east = (lon - lon0) * M_PER_DEG * lat0.to_radians().cos();
    let north = (lat - lat0) * M_PER_DEG;
    (round1(east), round1(north))
}

/// Rounds to a decimetre, which keeps the scene file small.
///
/// # Complexity
/// O(1).
fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// The tag value of a way, if any.
///
/// # Complexity
/// O(1).
fn tag<'a>(way: &'a Value, key: &str) -> Option<&'a str> {
    way.get("tags")?.get(key)?.as_str()
}

/// The leading number of a tag such as "32" or "32 m".
///
/// # Complexity
/// O(n) in the text length.
fn number(text: &str) -> Option<f64> {
    let end = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(text.len());
    text.get(..end)?.parse().ok()
}

/// How tall a building is and how we know: `tag` (height), `levels` (storeys), or `guess`
/// from its type and a steady spread taken from the way id, so the same place is always
/// built the same.
///
/// # Complexity
/// O(1).
pub fn building_height(way: &Value) -> (f64, &'static str) {
    if let Some(h) = tag(way, "height").and_then(number) {
        return (h.clamp(2.5, 400.0), "tag");
    }
    if let Some(l) = tag(way, "building:levels").and_then(number) {
        return ((l * 3.3 + 1.0).clamp(2.5, 400.0), "levels");
    }
    let base = match tag(way, "building").unwrap_or("yes") {
        "house" | "residential" | "detached" | "hut" | "shed" => 6.0,
        "apartments" | "dormitory" => 24.0,
        "office" | "commercial" | "hotel" | "retail" => 22.0,
        "industrial" | "warehouse" => 9.0,
        "roof" | "garage" | "garages" | "kiosk" => 3.5,
        _ => 10.0,
    };
    let id = way["id"].as_u64().unwrap_or(0);
    let spread = 0.75 + (id % 51) as f64 / 100.0;
    (round1(base * spread), "guess")
}

/// The width of a road in metres: from its lane count when mapped, else from its class.
/// `None` for a kind that is not drawn.
///
/// # Complexity
/// O(1).
pub fn road_width(way: &Value) -> Option<f64> {
    let class = match tag(way, "highway")? {
        "motorway" | "trunk" => 14.0,
        "motorway_link" | "trunk_link" | "primary_link" => 6.0,
        "primary" => 11.0,
        "secondary" => 9.0,
        "tertiary" | "unclassified" => 7.0,
        "residential" | "living_street" => 5.5,
        "service" => 3.5,
        "footway" | "pedestrian" | "path" | "cycleway" => 1.8,
        _ => return None,
    };
    let lanes = tag(way, "lanes").and_then(number);
    Some(lanes.map_or(class, |n| (n * 3.2).clamp(class.min(3.0), 30.0)))
}

/// True when motorbikes may not use the road: tolled, a motorway, a "motor road", or
/// tagged `motorcycle=no`. This is the Indonesian rule, read from the map.
///
/// # Complexity
/// O(1).
pub fn no_motorbike(way: &Value) -> bool {
    tag(way, "motorcycle") == Some("no")
        || tag(way, "toll") == Some("yes")
        || tag(way, "motorroad") == Some("yes")
        || matches!(tag(way, "highway"), Some("motorway" | "motorway_link"))
}

/// The points of a way as local metres.
///
/// # Complexity
/// O(p) for p points.
fn points(way: &Value, lat0: f64, lon0: f64) -> Vec<Value> {
    way["geometry"]
        .as_array()
        .map(|g| {
            g.iter()
                .filter_map(|p| {
                    let (lat, lon) = (p["lat"].as_f64()?, p["lon"].as_f64()?);
                    let (x, y) = project(lat0, lon0, lat, lon);
                    Some(json!([x, y]))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The layer of a way (negative below ground), 0 when not mapped.
///
/// # Complexity
/// O(1).
fn layer(way: &Value) -> i64 {
    tag(way, "layer").and_then(|s| s.parse().ok()).unwrap_or(0)
}

/// True for a way that is a park, a lawn, a wood or similar open green land.
///
/// # Complexity
/// O(1).
fn is_green(way: &Value) -> bool {
    matches!(
        tag(way, "leisure"),
        Some("park" | "garden" | "playground" | "pitch" | "recreation_ground" | "common")
    ) || matches!(
        tag(way, "landuse"),
        Some(
            "grass"
                | "forest"
                | "meadow"
                | "recreation_ground"
                | "village_green"
                | "orchard"
                | "cemetery"
        )
    ) || matches!(tag(way, "natural"), Some("wood" | "scrub" | "grassland"))
}

/// The point of a node element in local metres.
///
/// # Complexity
/// O(1).
fn node_xy(node: &Value, lat0: f64, lon0: f64) -> Option<[f64; 2]> {
    let (lat, lon) = (node.get("lat")?.as_f64()?, node.get("lon")?.as_f64()?);
    let (x, y) = project(lat0, lon0, lat, lon);
    Some([x, y])
}

/// Direction (radians) and width of the road segment nearest to `p`, if there is a road.
///
/// # Complexity
/// O(P) for P road points.
fn nearest_road(p: [f64; 2], roads: &[Value]) -> Option<(f64, f64)> {
    let xy = |v: &Value| Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?]);
    let mut best: Option<(f64, f64, f64)> = None;
    for road in roads {
        if matches!(
            road["kind"].as_str(),
            Some("footway" | "path" | "steps" | "cycleway" | "pedestrian")
        ) {
            continue;
        }
        let pts: Vec<[f64; 2]> = road["pts"]
            .as_array()
            .map(|a| a.iter().filter_map(xy).collect())
            .unwrap_or_default();
        for seg in pts.windows(2) {
            let (Some(a), Some(b)) = (seg.first(), seg.get(1)) else {
                continue;
            };
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let len2 = (dx * dx + dy * dy).max(1e-9);
            let u = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0);
            let d = (p[0] - a[0] - u * dx).hypot(p[1] - a[1] - u * dy);
            if best.is_none_or(|(bd, _, _)| d < bd) {
                best = Some((d, dy.atan2(dx), road["w"].as_f64().unwrap_or(6.0)));
            }
        }
    }
    best.map(|(_, ang, w)| (ang, w))
}

/// Crossings (with the road direction and width), bus stops, signals, lamps, metro entrances
/// and trees from the node elements.
///
/// # Complexity
/// O(N * P) for N nodes and P road points.
#[allow(clippy::type_complexity)]
fn street_furniture(
    elements: &[Value],
    lat0: f64,
    lon0: f64,
    roads: &[Value],
) -> (
    Vec<Value>,
    Vec<Value>,
    Vec<Value>,
    Vec<Value>,
    Vec<Value>,
    Vec<Value>,
) {
    let mut out = (vec![], vec![], vec![], vec![], vec![], vec![]);
    for node in elements.iter().filter(|e| e["type"] == "node") {
        let Some(p) = node_xy(node, lat0, lon0) else {
            continue;
        };
        let road = nearest_road(p, roads);
        match (
            tag(node, "highway"),
            tag(node, "railway"),
            tag(node, "natural"),
        ) {
            (Some("crossing"), _, _) => {
                let (ang, w) = road.unwrap_or((0.0, 6.0));
                out.0.push(json!({"at": p, "ang": ang, "w": w}));
            }
            (Some("bus_stop"), _, _) => out
                .1
                .push(json!({"at": p, "ang": road.map_or(0.0, |r| r.0)})),
            (Some("traffic_signals"), _, _) => out.2.push(json!({"at": p})),
            (Some("street_lamp"), _, _) => out.3.push(json!({"at": p})),
            (_, Some("subway_entrance"), _) => {
                out.4.push(json!({"at": p, "name": tag(node, "name")}))
            }
            (_, _, Some("tree")) => out.5.push(json!({"at": p})),
            _ => {}
        }
    }
    out
}

/// The scene file for Blender from the Overpass elements around (`lat0`, `lon0`).
///
/// # Complexity
/// O(E + P) for E elements and P points.
pub fn build_scene(elements: &[Value], lat0: f64, lon0: f64) -> Value {
    let (mut buildings, mut roads, mut rails, mut water, mut landmarks) =
        (vec![], vec![], vec![], vec![], vec![]);
    let mut parks = vec![];
    for way in elements {
        if way["type"] == "node" {
            continue;
        }
        let mut pts = points(way, lat0, lon0);
        if tag(way, "building").is_some() {
            if pts.len() > 3 {
                pts.pop();
            }
            if pts.len() < 3 {
                continue;
            }
            let (h, how) = building_height(way);
            let name = tag(way, "name");
            buildings.push(json!({"pts": pts, "h": h, "h_src": how, "name": name}));
            if let Some(n) = name {
                let k = pts.len().max(1) as f64;
                let mid = |i: usize| pts.iter().filter_map(|p| p.get(i)?.as_f64()).sum::<f64>() / k;
                landmarks.push(json!({"name": n, "at": [round1(mid(0)), round1(mid(1))], "h": h}));
            }
        } else if let Some(w) = road_width(way) {
            roads.push(json!({
                "pts": pts, "w": w, "kind": tag(way, "highway"), "name": tag(way, "name"),
                "lanes": tag(way, "lanes").and_then(number), "oneway": tag(way, "oneway") == Some("yes"),
                "bridge": tag(way, "bridge").is_some_and(|b| b != "no"),
                "tunnel": tag(way, "tunnel").is_some_and(|t| t != "no"),
                "layer": layer(way), "toll": tag(way, "toll") == Some("yes"),
                "no_motorbike": no_motorbike(way),
            }));
        } else if let Some(kind) = tag(way, "railway") {
            if matches!(kind, "rail" | "subway" | "light_rail" | "monorail" | "tram") {
                rails.push(json!({
                    "pts": pts, "kind": kind,
                    "tunnel": tag(way, "tunnel").is_some_and(|t| t != "no"),
                    "bridge": tag(way, "bridge").is_some_and(|b| b != "no"),
                    "layer": layer(way),
                }));
            }
        } else if is_green(way) && pts.len() > 3 {
            pts.pop();
            parks.push(json!({"pts": pts, "kind": tag(way, "leisure").or(tag(way, "landuse")).or(tag(way, "natural"))}));
        } else if tag(way, "natural") == Some("water") || tag(way, "waterway").is_some() {
            let area = tag(way, "natural") == Some("water");
            water.push(json!({"pts": pts, "area": area, "w": 6.0}));
        }
    }
    let furniture = street_furniture(elements, lat0, lon0, &roads);
    json!({
        "origin": {"lat": lat0, "lon": lon0}, "buildings": buildings, "roads": roads,
        "rails": rails, "water": water, "landmarks": landmarks, "parks": parks,
        "crossings": furniture.0, "stops": furniture.1, "signals": furniture.2, "lamps": furniture.3,
        "entrances": furniture.4, "trees": furniture.5,
        "credit": "(c) OpenStreetMap contributors, ODbL",
    })
}

/// The scene of one area, from the cache or the network. The geocode and the Overpass
/// answer are cached by the hash of what was asked.
///
/// # Complexity
/// O(E + P) to build; the first call also pays two network calls.
pub fn area_scene(area: &Value, cache: &Path, get: &mut Fetch<'_>) -> Result<Value, String> {
    fs::create_dir_all(cache).map_err(|e| format!("{}: {e}", cache.display()))?;
    let cached = |key: &str, ask: &mut dyn FnMut() -> Result<String, String>| {
        let file = cache.join(format!("{}.json", sha1_hex(key.as_bytes())));
        if let Ok(text) = fs::read_to_string(&file) {
            return Ok(text);
        }
        let text = ask()?;
        if text.trim() == "[]" {
            return Ok(text);
        }
        fs::write(&file, &text).map_err(|e| format!("{}: {e}", file.display()))?;
        Ok::<String, String>(text)
    };
    let radius = area["radius"]
        .as_f64()
        .unwrap_or(300.0)
        .clamp(100.0, 1500.0);
    let (lat, lon) = match (area["lat"].as_f64(), area["lon"].as_f64()) {
        (Some(a), Some(o)) => (a, o),
        _ => {
            let query = area["query"]
                .as_str()
                .ok_or("an area needs a query or lat/lon")?;
            // The first hit that names every part asked for; failing that, the one in the
            // right city that names the most of them.
            let parts = parts_of(query);
            let mut found: Option<(usize, (f64, f64))> = None;
            for variant in query_variants(query) {
                let url = geocode_url(&variant);
                let text = cached(&url, &mut || get(&url, None))?;
                let hits: Value =
                    serde_json::from_str(&text).map_err(|e| format!("geocode: {e}"))?;
                if let Ok((lat, lon, name)) = pick_place(&hits)
                    && in_city(&name, city_of(query).as_deref())
                {
                    let named = parts_named(&name, &parts);
                    if found.is_none_or(|(best, _)| named > best) {
                        found = Some((named, (lat, lon)));
                    }
                    // Asked with its district, the geocoder has already kept to it, even
                    // when the answer does not spell the district out.
                    if named == parts.len() || variant.ends_with(&parts.join(", ")) {
                        break;
                    }
                }
            }
            found
                .map(|(_, at)| at)
                .ok_or_else(|| format!("the place was not found: {query}"))?
        }
    };
    let ql = overpass_ql(lat, lon, radius);
    let text = cached(&format!("overpass{ql}"), &mut || {
        let mut last = String::new();
        for url in OVERPASS {
            match get(url, Some(&ql)) {
                Ok(text) if text.trim_start().starts_with('{') => return Ok(text),
                Ok(_) => last = format!("{url}: not a map answer"),
                Err(e) => last = e,
            }
        }
        Err(last)
    })?;
    let doc: Value = serde_json::from_str(&text).map_err(|e| format!("overpass: {e}"))?;
    let elements = doc
        .get("elements")
        .and_then(Value::as_array)
        .ok_or("overpass: no elements")?;
    Ok(build_scene(elements, lat, lon))
}

/// The land under the scene of an area (see [`crate::terrain`]), from the cache or the
/// height tiles.
///
/// # Complexity
/// O(grid), plus at most four tile downloads the first time.
pub fn area_land(scene: &Value, area: &Value, cache: &Path) -> Result<Value, String> {
    let part = |key: &str| scene.pointer(key).and_then(Value::as_f64);
    let (Some(lat), Some(lon)) = (part("/origin/lat"), part("/origin/lon")) else {
        return Err("the scene has no origin".to_owned());
    };
    let radius = area["radius"]
        .as_f64()
        .unwrap_or(300.0)
        .clamp(100.0, 1500.0);
    crate::terrain::fetch(lat, lon, radius, cache, &mut crate::terrain::http_bytes)
}

/// Adds to the scene of an area the buildings only machines have found (see
/// [`crate::overture`]) and returns how many.
///
/// # Complexity
/// O(F * K) worst case for F found outlines and K neighbours, plus the network the first
/// time.
pub fn area_fill(scene: &mut Value, area: &Value, cache: &Path) -> Result<usize, String> {
    let radius = area["radius"]
        .as_f64()
        .unwrap_or(300.0)
        .clamp(100.0, 1500.0);
    let found = crate::overture::found(scene, radius, cache, &mut crate::overture::http_range)?;
    Ok(crate::overture::add_missing(scene, &found, radius))
}

/// Makes the scene file of every area in `spec["areas"]` under `out/osm/` and tells each
/// `osm` prop where its file is (`args.data`).
///
/// # Complexity
/// O(A * (E + P)) for A areas, plus the network the first time.
pub fn resolve_areas(
    spec: &mut Value,
    cache: &Path,
    out: &Path,
    get: &mut Fetch<'_>,
) -> Result<(), String> {
    let Some(areas) = spec["areas"].as_object().cloned() else {
        return Ok(());
    };
    let dir = out.join("osm");
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for (key, area) in &areas {
        let mut scene = area_scene(area, cache, get)?;
        // The same buildings the plan was made with: the machine-found ones too.
        if area["overture"] == true {
            area_fill(&mut scene, area, cache)?;
        }
        // A spec whose cameras and things were put on the land gets its meshes on that land.
        if area["terrain"] == true {
            let land = area_land(&scene, area, cache)?;
            if let Some(fields) = scene.as_object_mut() {
                fields.insert("terrain".to_owned(), land);
            }
        }
        let file = dir.join(format!("{key}.json"));
        fs::write(&file, scene.to_string()).map_err(|e| format!("{}: {e}", file.display()))?;
        let path = file.display().to_string();
        let mesh = crate::osm_mesh::write_meshes(
            &crate::osm_plan::without_buildings(&scene, &area["replaced"]),
            &dir.join(key),
            crate::osm_mesh::SCALE,
            false,
        )?;
        let shots = spec["shots"].as_array_mut().into_iter().flatten();
        for prop in shots.flat_map(|s| s["props"].as_array_mut().into_iter().flatten()) {
            let wanted = prop.get("name").and_then(Value::as_str) == Some("osm")
                && prop.pointer("/args/area").and_then(Value::as_str) == Some(key.as_str());
            if let (true, Some(args)) = (wanted, prop.get_mut("args")) {
                args["data"] = json!(path);
                args["mesh"] = json!(mesh);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_server_is_tried_again_but_a_wrong_request_is_not() {
        assert!(busy("https://x/api: http status: 504"));
        assert!(busy("https://x/api: timeout: global"));
        assert!(!busy("https://x/api: http status: 400"));
    }

    fn way(tags: Value) -> Value {
        json!({"id": 7, "tags": tags, "geometry": [
            {"lat": -6.2020, "lon": 106.8222}, {"lat": -6.2020, "lon": 106.8232},
            {"lat": -6.2030, "lon": 106.8232}, {"lat": -6.2020, "lon": 106.8222}]})
    }

    #[test]
    fn a_degree_of_longitude_is_shorter_near_the_pole_than_at_the_equator() {
        let (east, north) = project(-6.2, 106.8, -6.2, 106.801);
        assert!((east - 110.7).abs() < 1.0, "{east}");
        assert_eq!(north, 0.0);
    }

    #[test]
    fn height_prefers_the_tag_then_the_levels_then_a_guess() {
        let tagged = way(json!({"building": "yes", "height": "32 m"}));
        assert_eq!(building_height(&tagged), (32.0, "tag"));
        let levels = way(json!({"building": "yes", "building:levels": "10"}));
        assert_eq!(building_height(&levels), (34.0, "levels"));
        let (h, how) = building_height(&way(json!({"building": "apartments"})));
        assert_eq!(how, "guess");
        assert!((18.0..=31.0).contains(&h), "{h}");
        let again = building_height(&way(json!({"building": "apartments"})));
        assert_eq!(
            (h, how),
            again,
            "the same way must always get the same height"
        );
    }

    #[test]
    fn motorbikes_are_banned_on_motorways_toll_and_tagged_roads() {
        assert!(no_motorbike(&way(json!({"highway": "motorway"}))));
        assert!(no_motorbike(&way(
            json!({"highway": "primary", "toll": "yes"})
        )));
        assert!(no_motorbike(&way(
            json!({"highway": "primary", "motorcycle": "no"})
        )));
        assert!(!no_motorbike(&way(json!({"highway": "primary"}))));
    }

    #[test]
    fn lanes_set_the_width_and_unknown_kinds_are_skipped() {
        assert_eq!(road_width(&way(json!({"highway": "primary"}))), Some(11.0));
        assert_eq!(
            road_width(&way(json!({"highway": "primary", "lanes": "4"}))),
            Some(12.8)
        );
        assert_eq!(road_width(&way(json!({"highway": "steps"}))), None);
    }

    #[test]
    fn the_geocoder_prefers_a_station_over_a_coffee_shop() {
        let hits = json!([
            {"lat": "-6.2020", "lon": "106.8222", "class": "amenity", "type": "cafe", "display_name": "Kopi"},
            {"lat": "-6.2019", "lon": "106.8239", "class": "railway", "type": "station", "display_name": "Dukuh Atas"}]);
        let (lat, lon, name) = pick_place(&hits).unwrap_or_default();
        assert_eq!((lat, lon, name.as_str()), (-6.2019, 106.8239, "Dukuh Atas"));
    }

    #[test]
    fn a_long_place_name_is_tried_in_shorter_forms() {
        let v = query_variants("Stasiun MRT Dukuh Atas BNI, Jakarta");
        assert_eq!(
            v.first().map(String::as_str),
            Some("Stasiun MRT Dukuh Atas BNI, Jakarta")
        );
        assert!(v.contains(&"Dukuh Atas BNI".to_owned()), "{v:?}");
        assert!(v.contains(&"Dukuh Atas".to_owned()), "{v:?}");
    }

    #[test]
    fn a_shortened_name_stays_in_its_city() {
        let v = query_variants("Perumahan Pesona Khayangan Mungil, Sukmajaya, Depok");
        assert!(v.contains(&"Pesona Khayangan, Depok".to_owned()), "{v:?}");
        let with_city = v.iter().position(|q| q == "Pesona Khayangan, Depok");
        let without = v.iter().position(|q| q == "Perumahan Pesona");
        assert!(with_city < without, "the city is tried first: {v:?}");
        assert_eq!(
            city_of("Malioboro, Yogyakarta").as_deref(),
            Some("Yogyakarta")
        );
        assert_eq!(city_of("Malioboro"), None);
        let surabaya = "Perumahan Pesona, Medokan Ayu, Surabaya, Jawa Timur";
        assert!(!in_city(surabaya, Some("Depok")));
        assert!(in_city(
            "Pesona Khayangan, Mekar Jaya, Depok",
            Some("depok")
        ));
        assert!(in_city(surabaya, None));
    }

    #[test]
    fn a_city_name_that_is_a_district_elsewhere_does_not_win() {
        let ask = "Perumahan Pesona Khayangan Mungil, Sukmajaya, Depok";
        let parts = parts_of(ask);
        assert_eq!(parts, ["Sukmajaya", "Depok"]);
        let sleman = "Perumahan Pesona, Caturtunggal, Depok, Sleman, Yogyakarta";
        let depok = "Pesona Khayangan, Mekar Jaya, Sukmajaya, Depok, Jawa Barat";
        assert!(parts_named(depok, &parts) > parts_named(sleman, &parts));
        let v = query_variants(ask);
        let district = v
            .iter()
            .position(|q| q == "Pesona Khayangan, Sukmajaya, Depok");
        let city = v.iter().position(|q| q == "Pesona Khayangan, Depok");
        assert!(district.is_some() && district < city, "{v:?}");
        // The estate's own name is asked before any name that starts with "Perumahan".
        let bare = v
            .iter()
            .position(|q| q == "Perumahan Pesona, Sukmajaya, Depok");
        assert!(district < bare, "{v:?}");
        assert!(
            !v.contains(&"Perumahan, Sukmajaya, Depok".to_owned()),
            "{v:?}"
        );
    }

    #[test]
    fn a_scene_has_buildings_roads_rails_and_landmarks() {
        let els = [
            way(json!({"building": "office", "name": "City Tower", "building:levels": "20"})),
            way(json!({"highway": "motorway", "name": "Tol"})),
            way(json!({"railway": "subway", "tunnel": "yes", "layer": "-2"})),
            way(json!({"natural": "water"})),
        ];
        let scene = build_scene(&els, -6.2, 106.82);
        assert_eq!(scene["buildings"].as_array().map(Vec::len), Some(1));
        assert_eq!(
            scene["buildings"][0]["pts"].as_array().map(Vec::len),
            Some(3)
        );
        assert_eq!(scene["roads"][0]["no_motorbike"], true);
        assert_eq!(scene["rails"][0]["tunnel"], true);
        assert_eq!(scene["rails"][0]["layer"], -2);
        assert_eq!(scene["landmarks"][0]["name"], "City Tower");
        assert_eq!(scene["water"].as_array().map(Vec::len), Some(1));
    }

    #[test]
    fn the_network_is_asked_once_and_the_second_film_uses_the_cache() {
        let dir = std::env::temp_dir().join(format!("sanggar-osm-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut calls = 0;
        let mut fake = |url: &str, form: Option<&str>| {
            calls += 1;
            Ok(if form.is_some() {
                json!({"elements": [way(json!({"building": "yes"}))]}).to_string()
            } else {
                assert!(url.contains("nominatim"));
                json!([{"lat": "-6.2", "lon": "106.82", "class": "railway", "display_name": "S"}])
                    .to_string()
            })
        };
        let mut spec = json!({
            "areas": {"kota": {"query": "Stasiun Dukuh Atas", "radius": 200}},
            "shots": [{"id": "a", "props": [{"kind": "build", "name": "osm", "args": {"area": "kota"}}]}]});
        let out = dir.join("out");
        for _ in 0..2 {
            let r = resolve_areas(&mut spec, &dir.join("cache"), &out, &mut fake);
            assert!(r.is_ok(), "{r:?}");
        }
        assert_eq!(calls, 2, "one geocode and one overpass call in all");
        let data = spec["shots"][0]["props"][0]["args"]["data"]
            .as_str()
            .unwrap_or("");
        assert!(data.ends_with("osm/kota.json"), "{data}");
        assert!(Path::new(data).exists());
        let mesh = spec["shots"][0]["props"][0]["args"]["mesh"]
            .as_str()
            .unwrap_or("");
        assert!(
            mesh.ends_with("osm/kota/manifest.json") && Path::new(mesh).exists(),
            "{mesh}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_crossing_takes_the_direction_and_width_of_the_road_it_is_on() {
        let road = json!({"kind": "primary", "w": 11.0, "pts": [[0.0, 0.0], [100.0, 0.0]]});
        let foot = json!({"kind": "footway", "w": 1.8, "pts": [[50.0, -2.0], [50.0, 40.0]]});
        let (ang, w) = nearest_road([50.0, 1.0], &[foot, road]).unwrap_or_default();
        assert_eq!(
            (ang, w),
            (0.0, 11.0),
            "footways do not count as the road to cross"
        );
    }

    #[test]
    fn nodes_become_street_furniture_and_greens_become_parks() {
        let node = |tags: Value| json!({"type": "node", "lat": -6.2, "lon": 106.82, "tags": tags});
        let els = [
            node(json!({"highway": "crossing"})),
            node(json!({"highway": "traffic_signals"})),
            node(json!({"railway": "subway_entrance"})),
            node(json!({"natural": "tree"})),
            way(json!({"leisure": "park"})),
            way(json!({"landuse": "residential"})),
        ];
        let scene = build_scene(&els, -6.2, 106.82);
        for (key, n) in [
            ("crossings", 1),
            ("signals", 1),
            ("entrances", 1),
            ("trees", 1),
            ("parks", 1),
        ] {
            assert_eq!(scene[key].as_array().map(Vec::len), Some(n), "{key}");
        }
    }
}
