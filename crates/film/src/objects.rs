//! The object registry: what a film may name, and how a shot proves it shows it.
//!
//! One loop per beat: the beat (six words at most) names things; every named thing must be
//! registered (it has a builder) and the shot must contain it. A word that names a concrete
//! thing but has no entry fails the tests, so somebody first researches the real thing and
//! builds it, instead of a raw stock asset standing in for it.

use serde_json::{Value, json};

/// Vehicle kinds the Blender kit can build.
pub const VEHICLES: &[&str] = &[
    "mpv",
    "sedan",
    "taksi",
    "angkot",
    "bajaj",
    "motor",
    "bus_tj",
    "kopaja",
    "metromini",
    "truk",
];
/// Kinds that count as a bus.
const BUSES: &[&str] = &["bus_tj", "kopaja", "metromini"];
/// Kinds that count as a minibus.
const MINIBUSES: &[&str] = &["angkot", "kopaja", "metromini"];

/// What a shot must contain for a thing to count as shown.
#[derive(Debug, Clone, Copy)]
pub enum Req {
    /// At least `min` vehicles whose kind is one of `kinds`.
    Vehicle {
        /// Accepted kinds.
        kinds: &'static [&'static str],
        /// How many are needed.
        min: usize,
    },
    /// A prop made by the builder of this name.
    Builder(&'static str),
    /// A stock asset whose name starts with this.
    Asset(&'static str),
    /// A route on a map.
    Route,
    /// At least this many people.
    People(usize),
    /// At least this many trees.
    Trees(usize),
    /// A label, containing this text (any label when `None`).
    Label(Option<&'static str>),
    /// Any one of these.
    Any(&'static [Req]),
}

/// One nameable thing.
#[derive(Debug, Clone, Copy)]
pub struct Entry {
    /// Short name used in reports.
    pub id: &'static str,
    /// Words that name it, lower case; a leading `=` means a whole word, not a part of one.
    pub words: &'static [&'static str],
    /// What the shot must contain.
    pub req: Req,
    /// A miss on a hard entry fails the gate; a soft one is only reported.
    pub hard: bool,
}

/// Shorthand for an entry.
///
/// # Complexity
/// O(1).
const fn e(id: &'static str, words: &'static [&'static str], req: Req, hard: bool) -> Entry {
    Entry {
        id,
        words,
        req,
        hard,
    }
}

/// Everything a story may name.
pub const REGISTRY: &[Entry] = &[
    e(
        "motor",
        &["sepeda motor", "=motor", "ojek", "ojol"],
        Req::Vehicle {
            kinds: &["motor"],
            min: 2,
        },
        true,
    ),
    e(
        "bus",
        &["=bus", "transjakarta", "busway"],
        Req::Vehicle {
            kinds: BUSES,
            min: 1,
        },
        true,
    ),
    e(
        "angkot",
        &["angkot", "mikrolet", "kopaja", "metromini"],
        Req::Vehicle {
            kinds: MINIBUSES,
            min: 1,
        },
        true,
    ),
    e(
        "taksi",
        &["taksi", "taxi"],
        Req::Vehicle {
            kinds: &["taksi"],
            min: 1,
        },
        true,
    ),
    e(
        "mobil",
        &["=mobil", "kendaraan", "merayap", "berbaris", "macet"],
        Req::Vehicle {
            kinds: VEHICLES,
            min: 6,
        },
        true,
    ),
    e(
        "truk",
        &["=truk", "truck"],
        Req::Vehicle {
            kinds: &["truk"],
            min: 1,
        },
        true,
    ),
    e(
        "bajaj",
        &["bajaj"],
        Req::Vehicle {
            kinds: &["bajaj"],
            min: 1,
        },
        true,
    ),
    e(
        "tol",
        &["=tol", "jalan layang", "arteri"],
        Req::Builder("toll"),
        true,
    ),
    e(
        "kereta",
        &["=kereta", "=mrt", "=krl", "=lrt", "komuter"],
        Req::Any(&[
            Req::Builder("train"),
            Req::Route,
            Req::Builder("cutaway"),
            Req::Builder("viaduct"),
        ]),
        true,
    ),
    e(
        "stasiun",
        &["peron", "stasiun"],
        Req::Any(&[Req::Builder("station"), Req::Route]),
        true,
    ),
    e(
        "terowongan",
        &["terowongan", "bawah tanah"],
        Req::Builder("cutaway"),
        true,
    ),
    e("depo", &["=depo"], Req::Builder("depo"), true),
    e(
        "insiden",
        &["kecelakaan", "insiden", "kejadian itu"],
        Req::Any(&[Req::Asset("ambulance"), Req::Asset("police")]),
        true,
    ),
    e(
        "mesin_bor",
        &["=bor", "menggali", "penggalian"],
        Req::Builder("tbm"),
        true,
    ),
    e(
        "crane",
        &[
            "konstruksi",
            "pembangunan",
            "peletakan",
            "proyek",
            "dibangun",
            "=crane",
            "derek",
            "alat berat",
        ],
        Req::Any(&[
            Req::Builder("crane"),
            Req::Asset("tractor-shovel"),
            Req::Builder("station"),
            Req::Builder("note"),
            Req::Route,
            Req::Builder("gedung"),
            Req::Label(None),
        ]),
        false,
    ),
    e(
        "simpang",
        &["simpang susun"],
        Req::Builder("cloverleaf"),
        true,
    ),
    e(
        "mal",
        &["pusat perbelanjaan", "=mal", "plaza"],
        Req::Builder("mall"),
        true,
    ),
    e(
        "layang",
        &["=layang", "viaduk"],
        Req::Builder("viaduct"),
        false,
    ),
    e(
        "peta",
        &[
            "kilometer",
            "=rute",
            "jalur raksasa",
            "sampai cikampek",
            "sampai balaraja",
            "peta",
        ],
        Req::Route,
        true,
    ),
    e(
        "kerumunan",
        &["sesak", "berdesakan", "ribuan warga", "antre"],
        Req::People(10),
        false,
    ),
    e(
        "ramai",
        &[
            "ramai",
            "padat",
            "keramaian",
            "lalu lalang",
            "hilir mudik",
            "ramai pengunjung",
        ],
        Req::People(8),
        false,
    ),
    e(
        "pohon",
        &["pohon", "rindang", "ruang hijau", "=taman"],
        Req::Trees(5),
        true,
    ),
    e(
        "warga",
        &[
            "=warga",
            "=orang",
            "penumpang",
            "pejalan",
            "wisatawan",
            "pengunjung",
            "pelancong",
        ],
        Req::Any(&[
            Req::People(3),
            Req::Vehicle {
                kinds: VEHICLES,
                min: 3,
            },
            Req::Route,
            Req::Builder("note"),
        ]),
        false,
    ),
    e("jicaadb", &["=jica"], Req::Label(Some("JICA")), false),
    e(
        "belumpasti",
        &["belum pasti", "andai-andai"],
        Req::Label(Some("?")),
        false,
    ),
    e(
        "gedung",
        &["gedung", "menara", "apartemen", "ruko"],
        Req::Builder("gedung"),
        false,
    ),
];

/// Words that name concrete things. Each must be matched by some registry entry (the tests
/// check it): add a word here when a story needs a new kind of thing, and the tests then
/// fail until the thing has a builder and an entry.
pub const WATCH: &[&str] = &[
    "motor",
    "ojek",
    "bajaj",
    "angkot",
    "kopaja",
    "metromini",
    "bus",
    "transjakarta",
    "taksi",
    "mobil",
    "truk",
    "kereta",
    "mrt",
    "krl",
    "lrt",
    "stasiun",
    "peron",
    "terowongan",
    "crane",
    "bor",
    "tol",
    "arteri",
    "simpang susun",
    "mal",
    "plaza",
    "gedung",
    "apartemen",
    "layang",
    "peta",
];

/// A thing a beat names that its shot does not contain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Miss {
    /// The beat that names it.
    pub beat: String,
    /// The registry id.
    pub id: &'static str,
    /// Whether it fails the gate.
    pub hard: bool,
}

/// Whether `text` holds `needle`, as a whole word when `whole`.
///
/// # Complexity
/// O(t) for a text of t bytes and a short needle.
fn holds(text: &str, needle: &str, whole: bool) -> bool {
    text.match_indices(needle).any(|(at, hit)| {
        if !whole {
            return true;
        }
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let before = text.get(..at).and_then(|s| s.chars().next_back());
        let after = text.get(at + hit.len()..).and_then(|s| s.chars().next());
        !before.is_some_and(word) && !after.is_some_and(word)
    })
}

/// Whether one of the entry's words is in `text` (already lower case).
///
/// # Complexity
/// O(k * t) for k words and a text of t bytes.
fn names(entry: &Entry, text: &str) -> bool {
    entry.words.iter().any(|w| match w.strip_prefix('=') {
        Some(whole) => holds(text, whole, true),
        None => holds(text, w, false),
    })
}

/// The registry entries a beat names.
///
/// # Complexity
/// O(R * k * t) for R entries, k words each and a beat of t bytes.
pub fn extract(beat: &str) -> Vec<&'static Entry> {
    let low = beat.to_lowercase();
    REGISTRY.iter().filter(|entry| names(entry, &low)).collect()
}

/// Whether a prop is a `build` of the named builder.
///
/// # Complexity
/// O(1).
fn builds(prop: &Value, builder: &str) -> bool {
    prop["kind"] == "build" && prop["name"] == builder
}

/// Whether the props contain what `req` asks for.
///
/// # Complexity
/// O(p) for p props (times the alternatives of an `Any`).
pub fn satisfied(req: &Req, props: &[Value]) -> bool {
    match req {
        Req::Any(options) => options.iter().any(|r| satisfied(r, props)),
        Req::Vehicle { kinds, min } => {
            let n = props
                .iter()
                .filter(|p| {
                    builds(p, "kendaraan")
                        && p.pointer("/args/kind")
                            .and_then(Value::as_str)
                            .is_some_and(|k| kinds.contains(&k))
                })
                .count();
            n >= *min
        }
        // A real building of the map, named on screen, shows the thing as well as a built one.
        Req::Builder(name) => props
            .iter()
            .any(|p| builds(p, name) || (p["kind"] == "real" && p["name"] == *name)),
        Req::Asset(prefix) => props.iter().any(|p| {
            p["kind"] == "asset" && p["name"].as_str().is_some_and(|n| n.starts_with(prefix))
        }),
        Req::Route => props.iter().any(|p| p["kind"] == "route"),
        Req::People(n) => props.iter().filter(|p| p["kind"] == "person").count() >= *n,
        Req::Trees(n) => {
            let planted: usize = props
                .iter()
                .filter(|p| p["kind"] == "trees")
                .map(|p| p["at"].as_array().map_or(0, Vec::len))
                .sum();
            planted >= *n
        }
        Req::Label(want) => props.iter().any(|p| {
            p["kind"] == "label"
                && want.is_none_or(|w| {
                    p["text"]
                        .as_str()
                        .is_some_and(|t| t.to_lowercase().contains(&w.to_lowercase()))
                })
        }),
    }
}

/// Turns what Blender saw (`{"kind:name": [samples inside, samples]}` for one shot) into props
/// that are really in view, so the same requirements decide whether a thing is *shown*, not
/// only whether it was placed. A key seen in `inside` samples counts as `ceil(inside / 3)`
/// things, because each thing is sampled at the start, middle and end of the shot.
///
/// # Complexity
/// O(k + n) for k keys and n props made.
pub fn seen_props(seen: &Value) -> Vec<Value> {
    let mut props = Vec::new();
    for (key, counts) in seen.as_object().into_iter().flatten() {
        let inside = counts.get(0).and_then(Value::as_u64).unwrap_or(0);
        let things = inside.div_ceil(3);
        let mut parts = key.splitn(3, ':');
        let (kind, name, sub) = (
            parts.next().unwrap_or(""),
            parts.next().unwrap_or(""),
            parts.next(),
        );
        let prop = match (kind, sub) {
            ("build", Some(sub)) => json!({"kind": "build", "name": name, "args": {"kind": sub}}),
            ("build", None) => json!({"kind": "build", "name": name}),
            ("asset", _) => json!({"kind": "asset", "name": name}),
            ("label", _) => {
                json!({"kind": "label", "text": key.strip_prefix("label:").unwrap_or("")})
            }
            (other, _) => json!({"kind": other}),
        };
        props.extend(std::iter::repeat_n(prop, things as usize));
    }
    props
}

/// Like [`check_shot`] but against the props Blender reports as in view.
///
/// # Complexity
/// O(b * (R * k * t) + p) for b beats and the props seen.
pub fn check_seen(seen: &Value, beats: &[String]) -> Vec<Miss> {
    check_shot(&json!({"props": seen_props(seen)}), beats)
}

/// Every thing named by one of `beats` that `shot` does not contain.
///
/// # Complexity
/// O(b * (R * k * t + p)) for b beats, R entries, k words, t bytes per beat and p props.
pub fn check_shot(shot: &Value, beats: &[String]) -> Vec<Miss> {
    let props: &[Value] = shot["props"].as_array().map_or(&[], Vec::as_slice);
    let mut misses = Vec::new();
    for beat in beats {
        for entry in extract(beat) {
            if !satisfied(&entry.req, props) {
                misses.push(Miss {
                    beat: beat.clone(),
                    id: entry.id,
                    hard: entry.hard,
                });
            }
        }
    }
    misses
}

/// Watch-words in `text` that no registry entry names: a thing nobody has built yet.
///
/// # Complexity
/// O(W * (t + R * k)) for W watch-words, a text of t bytes, R entries and k words each.
pub fn uncovered_words(text: &str) -> Vec<&'static str> {
    let low = text.to_lowercase();
    WATCH
        .iter()
        .copied()
        .filter(|w| holds(&low, w, true) && !REGISTRY.iter().any(|entry| names(entry, w)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cars(kind: &str, n: usize) -> Vec<Value> {
        (0..n)
            .map(|_| json!({"kind": "build", "name": "kendaraan", "args": {"kind": kind}}))
            .collect()
    }

    #[test]
    fn trees_that_are_named_must_be_planted_and_a_first_stage_is_not_a_park() {
        let beats = vec!["pepohonan dan ruang hijau".to_owned()];
        let bare = json!({"props": []});
        assert!(
            check_shot(&bare, &beats)
                .iter()
                .any(|m| m.id == "pohon" && m.hard)
        );
        let at: Vec<[f64; 3]> = (0..5).map(|i| [f64::from(i), 0.0, 0.0]).collect();
        let planted = json!({"props": [{"kind": "trees", "at": at}]});
        assert!(check_shot(&planted, &beats).is_empty());
        assert!(
            extract("Tahap pertamanya direncanakan")
                .iter()
                .all(|e| e.id != "pohon")
        );
    }

    #[test]
    fn a_busy_place_asks_for_eight_people_not_three() {
        let beat = "Plaza Malioboro ramai pengunjung yang keluar masuk";
        assert!(extract(beat).iter().any(|e| e.id == "ramai"));
        let few = json!({"props": (0..3).map(|_| json!({"kind": "person"})).collect::<Vec<_>>()});
        assert!(
            check_shot(&few, &[beat.to_owned()])
                .iter()
                .any(|m| m.id == "ramai")
        );
        let many = json!({"props": (0..8).map(|_| json!({"kind": "person"})).collect::<Vec<_>>()});
        assert!(
            check_shot(&many, &[beat.to_owned()])
                .iter()
                .all(|m| m.id != "ramai")
        );
    }

    #[test]
    fn naming_a_motorbike_with_none_in_the_shot_is_a_hard_miss() {
        let shot = json!({"props": cars("mpv", 8)});
        let beat = "sepeda motor berbaris panjang".to_owned();
        let miss = check_shot(&shot, std::slice::from_ref(&beat));
        assert!(miss.contains(&Miss {
            beat,
            id: "motor",
            hard: true
        }));
    }

    #[test]
    fn two_motorbikes_show_the_motorbike_and_whole_words_are_respected() {
        let shot = json!({"props": cars("motor", 2)});
        assert!(check_shot(&shot, &["motor lewat".to_owned()]).is_empty());
        assert!(extract("motorik halus").is_empty());
        assert!(!extract("kereta melaju").is_empty());
        assert!(extract("perkereta").is_empty());
    }

    #[test]
    fn a_tunnel_needs_the_cutaway_and_a_train_accepts_a_route() {
        let bare = json!({"props": []});
        assert!(
            check_shot(&bare, &["terowongan bawah tanah".to_owned()])
                .iter()
                .any(|m| m.id == "terowongan")
        );
        let map = json!({"props": [{"kind": "route"}]});
        assert!(check_shot(&map, &["MRT Timur-Barat masih rencana.".to_owned()]).is_empty());
    }

    #[test]
    fn every_watch_word_has_a_registry_entry() {
        for w in WATCH {
            assert!(
                REGISTRY.iter().any(|entry| names(entry, w)),
                "watch word '{w}' has no registry entry"
            );
        }
        assert!(uncovered_words("kereta dan taksi di stasiun").is_empty());
    }

    #[test]
    fn vehicle_kinds_in_the_registry_are_all_known() {
        for entry in REGISTRY {
            if let Req::Vehicle { kinds, .. } = entry.req {
                assert!(kinds.iter().all(|k| VEHICLES.contains(k)), "{}", entry.id);
            }
        }
    }

    /// Vehicles that may not use an Indonesian toll road (UU 38/2004, PP 15/2005): bikes and three-wheelers, small public transport.
    const NOT_ON_TOLL: [&str; 6] = ["motor", "bajaj", "angkot", "kopaja", "metromini", "bus_tj"];

    #[test]
    fn no_motorbike_or_angkot_is_placed_on_the_toll_deck() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../helpers/film/specs/mrt_jakarta.json"
        );
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        let spec: Value = serde_json::from_str(&text).unwrap();
        let mut wrong = Vec::new();
        for shot in spec["shots"].as_array().unwrap() {
            for p in shot["props"].as_array().into_iter().flatten() {
                let kind = p
                    .pointer("/args/kind")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let z = p
                    .pointer("/args/at/2")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0);
                if NOT_ON_TOLL.contains(&kind) && z > 0.3 {
                    wrong.push(format!("{}: {} at height {}", shot["id"], kind, z));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    #[test]
    fn the_real_film_names_nothing_it_does_not_show() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../helpers/film/specs/mrt_jakarta.json"
        );
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        let spec: Value = serde_json::from_str(&text).unwrap();
        let mut hard = Vec::new();
        for shot in spec["shots"].as_array().unwrap() {
            let beats = crate::beats::split_beats(
                shot["narration"].as_str().unwrap_or(""),
                crate::beats::MAX_WORDS,
            );
            for m in check_shot(shot, &beats) {
                if m.hard {
                    hard.push(format!("{}: '{}' names {}", shot["id"], m.beat, m.id));
                }
            }
            assert!(uncovered_words(shot["narration"].as_str().unwrap_or("")).is_empty());
        }
        assert!(hard.is_empty(), "{hard:?}");
    }
    #[test]
    fn a_thing_placed_but_never_in_view_is_not_shown() {
        let seen = json!({"build:tbm": [0, 3], "build:cutaway": [3, 3]});
        let beats = ["mesin bor raksasa bekerja".to_owned()];
        assert!(
            check_seen(&seen, &beats)
                .iter()
                .any(|m| m.id == "mesin_bor")
        );
        let seen = json!({"build:tbm": [2, 3]});
        assert!(check_seen(&seen, &beats).is_empty());
    }

    #[test]
    fn seen_vehicles_keep_their_kind_and_count() {
        let seen = json!({"build:kendaraan:motor": [6, 6], "build:kendaraan:mpv": [3, 3]});
        let props = seen_props(&seen);
        assert_eq!(props.len(), 3);
        assert!(check_seen(&seen, &["sepeda motor melaju".to_owned()]).is_empty());
        assert!(!check_seen(&seen, &["taksi menunggu".to_owned()]).is_empty());
    }
}
