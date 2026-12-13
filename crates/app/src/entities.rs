//! Open vocabulary for scenes: the agent names whatever a scene needs, and each name is
//! resolved to something the 3D program can show. No I/O except reading the policy file.
//!
//! A name ends in one of two ways today: an asset the 3D program already has, or a text label.
//! The names that ended as labels are returned as *wanted*, which is what a later stage builds.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::director::THINGS;

/// Most kinds of thing one scene may hold.
pub const MAX_KINDS: usize = 8;
/// Most copies of one kind.
pub const MAX_COUNT: u32 = 50;
/// How many kinds the 3D program lays out today; the rest are kept in the plan, not drawn.
pub const DRAWN_NOW: usize = 3;
/// Longest name kept, in characters.
pub const NAME: usize = 40;

/// How much a thing matters in its scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// What the line is about.
    Lead,
    /// Helps to tell it.
    Support,
    /// Sets the scene.
    Background,
}

impl Role {
    /// The role named by `text`; support when it is not one of the three.
    ///
    /// # Complexity
    /// O(1).
    pub fn parse(text: &str) -> Self {
        match text.trim().to_lowercase().as_str() {
            "lead" => Self::Lead,
            "background" => Self::Background,
            _ => Self::Support,
        }
    }
}

/// One thing a scene needs, as the agent named it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entity {
    /// The name, in the language of the story.
    pub name: String,
    /// The same thing in English, which the catalog knows best.
    #[serde(default)]
    pub english: String,
    /// `object`, `creature`, `plant`, `building`, `symbol` or `feature`.
    #[serde(default)]
    pub kind: String,
    /// One sentence about how it looks.
    #[serde(default)]
    pub about: String,
    /// How long its longest side is in real life, in centimetres; 0 when not told.
    #[serde(default)]
    pub size_cm: u32,
    /// How many copies.
    pub count: u32,
    /// How much it matters.
    pub role: Role,
    /// A name from [`crate::director::ACTIONS`].
    pub action: String,
}

/// Where an entity ended up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    /// An asset the 3D program has.
    Asset(&'static str),
    /// A thing the agent built from shapes earlier, by its name.
    Custom(String),
    /// Words drawn over the scene instead.
    Label(String),
}

/// Why an entity became what it became.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The catalog has it.
    Matched,
    /// A thing built from shapes stands for it.
    Made,
    /// The policy says it is not drawn as itself.
    Sacred,
    /// Nothing the 3D program has fits; a later stage can make it.
    Unknown,
}

/// An entity with its outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// What was asked for.
    pub entity: Entity,
    /// What it became.
    pub resolution: Resolution,
    /// Why.
    pub why: Why,
}

/// A thing a story asked for that the 3D program could not make.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Wanted {
    /// Its name.
    pub name: String,
    /// Its name in English, if the agent gave one.
    pub english: String,
    /// Its kind.
    pub kind: String,
    /// How it should look.
    pub about: String,
    /// Its longest side in real life, in centimetres; 0 when not told.
    pub size_cm: u32,
    /// The scenes that wanted it, from 1.
    pub scenes: Vec<usize>,
}

/// Names the policy keeps from being drawn as themselves: the words of a person's own
/// `policy.md`, or the built-in list when there is none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Policy {
    words: Vec<String>,
}

/// The built-in list: prophets, angels and holy figures of the large religions.
const SACRED: &str = "nabi rasul malaikat jibril mikail muhammad nuh ibrahim ismail ishaq yakub \
yusuf musa harun daud sulaiman ayub yunus isa idris adam hud saleh luth syuaib zakaria yahya \
ilyas ilyasa dzulkifli yesus tuhan allah buddha prophet messenger angel gabriel noah abraham \
moses jesus joseph god";

impl Policy {
    /// The built-in policy.
    ///
    /// # Complexity
    /// O(w) for w words.
    pub fn standard() -> Self {
        Self {
            words: SACRED.split_whitespace().map(str::to_owned).collect(),
        }
    }

    /// The policy in `path` if the file exists, otherwise the built-in one. Each line of the
    /// file that starts with `-` holds a word or several; everything else is ignored.
    ///
    /// # Complexity
    /// O(n) in the size of the file.
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::from_text(&text),
            Err(_) => Self::standard(),
        }
    }

    /// The policy written in `text`.
    ///
    /// # Complexity
    /// O(n) in the size of the text.
    pub fn from_text(text: &str) -> Self {
        let words = text
            .lines()
            .filter_map(|line| line.trim().strip_prefix('-'))
            .flat_map(|rest| tokens(rest).into_iter())
            .collect();
        Self { words }
    }

    /// The text of the built-in policy, to be written once so the person can edit it.
    ///
    /// # Complexity
    /// O(w) for w words.
    pub fn standard_text() -> String {
        let list: Vec<String> = SACRED
            .split_whitespace()
            .map(|w| format!("- {w}"))
            .collect();
        format!(
            "# Not drawn as themselves\n\nThings with these names are never made into a person or \
             an object. They are shown as a written label instead. One word per line, each \
             starting with `-`. Delete a line to allow the word.\n\n{}\n",
            list.join("\n")
        )
    }

    /// Whether a whole word of `name` is on the list.
    ///
    /// # Complexity
    /// O(t w) for t words in the name and w in the policy.
    pub fn holds(&self, name: &str) -> bool {
        tokens(name).iter().any(|t| self.words.contains(t))
    }
}

/// The lower-case words of `text`, letters and digits only.
///
/// # Complexity
/// O(n).
pub(crate) fn tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// The other names each asset goes by, in English and Indonesian.
const ALIASES: [(&str, &str); 65] = [
    (
        "person",
        "person people man woman human crowd orang manusia pria wanita kerumunan warga penduduk kaum",
    ),
    ("tree", "tree forest wood palm pohon hutan kayu kurma"),
    ("plant", "plant sprout seed tanaman tunas benih bibit"),
    ("heart", "heart love hati cinta jantung"),
    ("brain", "brain mind otak pikiran"),
    ("apple", "apple fruit apel buah"),
    ("house", "house home rumah"),
    ("building", "building office city town gedung kantor kota"),
    ("shop", "shop store market toko pasar warung"),
    ("factory", "factory industry pabrik industri"),
    ("bank", "bank"),
    ("hospital", "hospital clinic klinik rumahsakit"),
    ("car", "car mobil"),
    ("motorbike", "motorbike motorcycle motor"),
    ("truck", "truck truk"),
    ("bus", "bus"),
    ("plane", "plane airplane pesawat"),
    ("rocket", "rocket roket"),
    (
        "ship",
        "ship boat ark vessel kapal perahu bahtera sampan biduk",
    ),
    ("train", "train metro mrt lrt krl kereta commuter"),
    ("station", "station platform stasiun peron halte"),
    ("tunnel", "tunnel underground terowongan"),
    ("crane", "crane construction derek proyek konstruksi"),
    ("excavator", "excavator digger backhoe ekskavator beko"),
    ("coins", "coins coin koin receh"),
    ("money", "money cash salary uang duit gaji"),
    ("wallet", "wallet dompet"),
    ("piggy_bank", "piggybank savings celengan tabungan"),
    ("parcel", "parcel package box paket kotak"),
    ("shopping_bag", "bag shopping tas belanja"),
    ("cart", "cart trolley keranjang troli"),
    ("chart_up", "growth increase profit kenaikan untung"),
    ("chart_down", "decline loss decrease penurunan rugi"),
    ("arrow_up", "ascent rise naik"),
    ("arrow_down", "descent drop turun"),
    ("check", "check tick correct benar centang"),
    ("cross", "cross wrong salah silang"),
    (
        "question",
        "question why doubt pertanyaan tanya ragu mengapa",
    ),
    ("warning", "warning danger peringatan bahaya awas"),
    ("flag", "flag goal target bendera tujuan"),
    ("trophy", "trophy victory success piala juara kemenangan"),
    ("phone", "phone smartphone ponsel hp telepon"),
    ("laptop", "laptop computer komputer"),
    (
        "book",
        "book scripture notes kitab buku catatan quran bible",
    ),
    ("bed", "bed sleep kasur tidur"),
    ("chair", "chair seat kursi"),
    ("cup", "cup coffee tea cangkir kopi teh gelas"),
    ("bottle", "bottle botol"),
    ("food", "food meal bread makanan roti makan"),
    ("cigarette", "cigarette rokok"),
    ("medicine", "medicine drug pill obat"),
    ("clock", "clock time jam waktu deadline"),
    ("calendar", "calendar date kalender tanggal"),
    ("lightbulb", "lightbulb idea light lamp lampu ide cahaya"),
    ("lock", "lock padlock gembok kunci"),
    ("shield", "shield protection perisai tameng perlindungan"),
    ("gear", "gear machine cog mesin sistem"),
    ("magnifier", "magnifier search research riset cari"),
    ("globe", "globe world earth bumi dunia"),
    ("fire", "fire flame api kobaran"),
    (
        "water_drop",
        "water drop flood wave sea river air banjir gelombang laut sungai tetes",
    ),
    ("rain", "rain storm hujan badai"),
    ("sun", "sun sunrise matahari mentari"),
    ("rock", "rock stone mountain boulder hill batu gunung bukit"),
    ("gold", "gold emas"),
];

/// The asset whose names include a word of `entity`'s name or English name, if any.
///
/// # Complexity
/// O(a t) for the 60 assets' aliases and t words of the entity.
pub(crate) fn matching(entity: &Entity) -> Option<&'static str> {
    let words: Vec<String> = tokens(&entity.english)
        .into_iter()
        .chain(tokens(&entity.name))
        .collect();
    // Earlier words win, and the English name is read first.
    words.iter().find_map(|word| {
        ALIASES
            .iter()
            .find(|(_, names)| names.split_whitespace().any(|n| n == word))
            .map(|(id, _)| *id)
    })
}

/// The assets a line of text mentions, in the order they are mentioned, each once. Endings
/// such as Indonesian `-nya`, `-lah` and `-kah` are ignored.
///
/// # Complexity
/// O(w a) for w words in the text and the alias list of a assets.
pub fn detect(text: &str) -> Vec<&'static str> {
    let mut found: Vec<&'static str> = Vec::new();
    for word in tokens(text) {
        let bare = ["nya", "lah", "kah"]
            .iter()
            .find_map(|end| word.strip_suffix(end).filter(|w| w.len() > 2))
            .unwrap_or(&word);
        let hit = ALIASES
            .iter()
            .find(|(_, names)| names.split_whitespace().any(|n| n == word || n == bare));
        if let Some((id, _)) = hit
            && !found.contains(id)
        {
            found.push(id);
        }
    }
    found
}

/// The weather and water a text speaks of, which the 3D program draws as part of the scene:
/// `flood` (water rising), `rain`, `storm` (dark sky) and `night`. Each at most once, in a fixed
/// order.
///
/// # Complexity
/// O(w k) for w words in the text and k keywords.
pub fn weather(text: &str) -> Vec<&'static str> {
    const KINDS: [(&str, &str); 4] = [
        ("flood", "banjir bah flood deluge"),
        ("rain", "hujan rain gerimis downpour"),
        ("storm", "badai petir mendung storm thunder gelap tempest"),
        ("night", "malam night bintang stars"),
    ];
    let said = tokens(text);
    KINDS
        .iter()
        .filter(|(_, words)| {
            words
                .split_whitespace()
                .any(|w| said.iter().any(|s| s == w))
        })
        .map(|(kind, _)| *kind)
        .collect()
}

/// Whether a text says that water went down or dried, which ends a flood.
///
/// # Complexity
/// O(w) for w words in the text.
pub fn dried(text: &str) -> bool {
    tokens(text).iter().any(|w| {
        [
            "surut",
            "reda",
            "kering",
            "mengering",
            "receded",
            "dry",
            "dried",
        ]
        .contains(&w.as_str())
    })
}

/// Whether a text says that something went under water.
///
/// # Complexity
/// O(w) for w words in the text.
pub fn sank(text: &str) -> bool {
    tokens(text).iter().any(|w| {
        [
            "tenggelam",
            "tenggelamlah",
            "karam",
            "sank",
            "sink",
            "sinks",
            "sinking",
            "drowned",
        ]
        .contains(&w.as_str())
    })
}

/// Whether a text speaks of many people rather than one.
///
/// # Complexity
/// O(w) for w words in the text.
pub fn crowd(text: &str) -> bool {
    tokens(text).iter().any(|w| {
        [
            "kaum",
            "warga",
            "penduduk",
            "kerumunan",
            "orang-orang",
            "pengikut",
            "crowd",
            "people",
            "followers",
        ]
        .contains(&w.as_str())
    })
}

/// Where `entity` ends up. `built` names the thing already built for an entity, if any.
///
/// # Complexity
/// O(a t) as for [`matching`], plus the policy check and one call of `built`.
pub fn resolve(
    entity: &Entity,
    policy: &Policy,
    built: &dyn Fn(&Entity) -> Option<String>,
) -> (Resolution, Why) {
    let label = || Resolution::Label(entity.name.trim().to_owned());
    if policy.holds(&entity.name) || policy.holds(&entity.english) {
        return (label(), Why::Sacred);
    }
    // A real thing that was shaped from a picture, or built, stands before the catalog's
    // stand-in for it; the catalog stays the fallback when nothing was made.
    if concrete(entity)
        && let Some(name) = built(entity)
    {
        return (Resolution::Custom(name), Why::Made);
    }
    match matching(entity) {
        Some(asset) if THINGS.iter().any(|(name, _)| *name == asset) => {
            (Resolution::Asset(asset), Why::Matched)
        }
        _ => match built(entity) {
            Some(name) => (Resolution::Custom(name), Why::Made),
            None => (label(), Why::Unknown),
        },
    }
}

/// Whether the entity is a real thing that can be shaped from a picture: not a symbol, a
/// feature of the scene or a person, who stay the studio's own figures.
///
/// # Complexity
/// O(a t) as for [`matching`].
pub fn concrete(entity: &Entity) -> bool {
    matches!(
        entity.kind.as_str(),
        "object" | "creature" | "plant" | "building"
    ) && matching(entity) != Some("person")
}

/// The real things the catalog stood in for, merged by name: what could be shaped from a
/// picture instead.
///
/// # Complexity
/// O(r log r) for r resolved entities over all scenes.
pub fn stood_in(scenes: &[Vec<Resolved>]) -> Vec<Wanted> {
    let chosen: Vec<Vec<Resolved>> = scenes
        .iter()
        .map(|scene| {
            scene
                .iter()
                .filter(|r| r.why == Why::Matched && concrete(&r.entity))
                .cloned()
                .map(|mut r| {
                    r.why = Why::Unknown;
                    r
                })
                .collect()
        })
        .collect();
    wanted(&chosen)
}

/// `entities` made fit for one scene: bad names dropped, counts bounded, the most important
/// first, at most [`MAX_KINDS`] kept. Also how many were left out.
///
/// # Complexity
/// O(e log e) for e entities.
pub fn budgeted(mut entities: Vec<Entity>) -> (Vec<Entity>, usize) {
    entities.retain(|e| !e.name.trim().is_empty());
    for e in &mut entities {
        e.name = e.name.split_whitespace().collect::<Vec<_>>().join(" ");
        e.name = e.name.chars().take(NAME).collect();
        e.count = e.count.clamp(1, MAX_COUNT);
    }
    // A stable sort keeps the agent's own order inside a role.
    entities.sort_by_key(|e| e.role);
    let left_out = entities.len().saturating_sub(MAX_KINDS);
    entities.truncate(MAX_KINDS);
    (entities, left_out)
}

/// The things a scene asked for that could not be made, merged by name.
///
/// # Complexity
/// O(r log r) for r resolved entities over all scenes.
pub fn wanted(scenes: &[Vec<Resolved>]) -> Vec<Wanted> {
    let mut found: BTreeMap<String, Wanted> = BTreeMap::new();
    for (number, scene) in scenes.iter().enumerate() {
        for one in scene.iter().filter(|r| r.why == Why::Unknown) {
            let key = one.entity.name.to_lowercase();
            let entry = found.entry(key).or_insert_with(|| Wanted {
                name: one.entity.name.clone(),
                english: one.entity.english.clone(),
                kind: one.entity.kind.clone(),
                about: one.entity.about.clone(),
                size_cm: one.entity.size_cm,
                scenes: Vec::new(),
            });
            if entry.scenes.last() != Some(&(number + 1)) {
                entry.scenes.push(number + 1);
            }
        }
    }
    found.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(name: &str, english: &str, role: Role) -> Entity {
        Entity {
            name: name.into(),
            english: english.into(),
            kind: "object".into(),
            about: String::new(),
            size_cm: 0,
            count: 1,
            role,
            action: "appear".into(),
        }
    }

    #[test]
    fn rail_and_building_works_are_found_by_their_names_in_both_languages() {
        let policy = Policy::standard();
        let found = |n: &str, e: &str| resolve(&entity(n, e, Role::Lead), &policy, &|_| None).0;
        assert_eq!(found("kereta MRT", ""), Resolution::Asset("train"));
        assert_eq!(found("", "metro train"), Resolution::Asset("train"));
        assert_eq!(found("stasiun", ""), Resolution::Asset("station"));
        assert_eq!(found("terowongan", ""), Resolution::Asset("tunnel"));
        assert_eq!(found("crane proyek", ""), Resolution::Asset("crane"));
        assert_eq!(
            found("ekskavator", "digger"),
            Resolution::Asset("excavator")
        );
    }

    #[test]
    fn every_alias_names_an_asset_the_3d_program_has() {
        for (id, names) in ALIASES {
            assert!(THINGS.iter().any(|(t, _)| *t == id), "{id}");
            assert!(!names.is_empty(), "{id}");
        }
        assert_eq!(ALIASES.len(), THINGS.len());
        for (id, _) in THINGS {
            assert!(ALIASES.iter().any(|(a, _)| *a == id), "{id} has no aliases");
        }
    }

    #[test]
    fn names_in_either_language_find_their_asset() {
        let policy = Policy::standard();
        let found = |n: &str, e: &str| resolve(&entity(n, e, Role::Lead), &policy, &|_| None);
        assert_eq!(
            found("bahtera", ""),
            (Resolution::Asset("ship"), Why::Matched)
        );
        assert_eq!(
            found("hujan deras", "heavy rain").0,
            Resolution::Asset("rain")
        );
        assert_eq!(found("banjir", "").0, Resolution::Asset("water_drop"));
        assert_eq!(
            found("kapal besar", "large ship").0,
            Resolution::Asset("ship")
        );
        assert_eq!(found("pohon kurma", "").0, Resolution::Asset("tree"));
        // The English name is read first, so a clear English word beats a vague local one.
        assert_eq!(found("harta", "gold").0, Resolution::Asset("gold"));
    }

    #[test]
    fn what_the_3d_program_cannot_make_becomes_a_label_and_is_wanted() {
        let policy = Policy::standard();
        let (resolution, why) =
            resolve(&entity("unta", "camel", Role::Support), &policy, &|_| None);
        assert_eq!(
            (resolution, why),
            (Resolution::Label("unta".into()), Why::Unknown)
        );
        let scenes = vec![
            vec![Resolved {
                entity: entity("Unta", "camel", Role::Lead),
                resolution: Resolution::Label("Unta".into()),
                why: Why::Unknown,
            }],
            vec![Resolved {
                entity: entity("unta", "camel", Role::Lead),
                resolution: Resolution::Label("unta".into()),
                why: Why::Unknown,
            }],
        ];
        let wanted = wanted(&scenes);
        assert_eq!(wanted.len(), 1, "merged by name, case aside");
        assert_eq!(wanted.first().map(|w| w.scenes.clone()), Some(vec![1, 2]));
    }

    #[test]
    fn a_thing_made_earlier_beats_the_catalog_for_real_things_but_not_for_people_or_symbols() {
        let policy = Policy::standard();
        let built = |e: &Entity| (e.name == "palu").then(|| "c_hammer".to_owned());
        let (resolution, why) = resolve(&entity("palu", "hammer", Role::Lead), &policy, &built);
        assert_eq!(
            (resolution, why),
            (Resolution::Custom("c_hammer".into()), Why::Made)
        );
        let ship = |_: &Entity| Some("c_ship_model".to_owned());
        assert_eq!(
            resolve(&entity("kapal", "ship", Role::Lead), &policy, &ship).1,
            Why::Made,
            "a real thing that was made stands before the catalog's stand-in"
        );
        let mut symbol = entity("kapal", "ship", Role::Lead);
        symbol.kind = "symbol".into();
        assert_eq!(resolve(&symbol, &policy, &ship).1, Why::Matched);
        let man = entity("orang", "man", Role::Lead);
        assert_eq!(
            resolve(&man, &policy, &ship).1,
            Why::Matched,
            "people stay figures"
        );
        assert_eq!(
            resolve(&entity("Nabi", "", Role::Lead), &policy, &ship).1,
            Why::Sacred
        );
    }

    #[test]
    fn real_things_the_catalog_stood_in_for_are_listed_for_shaping() {
        let policy = Policy::standard();
        let one = |name: &str, english: &str, kind: &str| {
            let mut e = entity(name, english, Role::Lead);
            e.kind = kind.into();
            let (resolution, why) = resolve(&e, &policy, &|_| None);
            Resolved {
                entity: e,
                resolution,
                why,
            }
        };
        let scenes = vec![vec![
            one("kapal", "ship", "object"),
            one("orang", "man", "creature"),
            one("hati", "heart", "symbol"),
        ]];
        let names: Vec<_> = stood_in(&scenes).into_iter().map(|w| w.name).collect();
        assert_eq!(names, ["kapal"], "no person, no symbol");
        assert!(wanted(&scenes).is_empty(), "they were matched, not missing");
    }

    #[test]
    fn holy_figures_are_never_drawn_as_a_person_or_thing() {
        let policy = Policy::standard();
        for (name, english) in [
            ("Nabi Nuh", "prophet Noah"),
            ("Nuh", ""),
            ("malaikat", "angel"),
            ("sosok", "Moses"),
        ] {
            let (resolution, why) = resolve(&entity(name, english, Role::Lead), &policy, &|_| None);
            assert_eq!(why, Why::Sacred, "{name}");
            assert!(matches!(resolution, Resolution::Label(_)), "{name}");
        }
        // A word that only contains a listed word is not that word.
        assert_eq!(
            resolve(&entity("bisa", "", Role::Lead), &policy, &|_| None).1,
            Why::Unknown
        );
    }

    #[test]
    fn a_persons_own_policy_replaces_the_built_in_one() {
        let dir = std::env::temp_dir().join(format!("sanggar-policy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("policy.md");
        assert!(
            Policy::load(&path).holds("nabi"),
            "no file: the built-in list"
        );
        std::fs::write(&path, "# mine\n\n- dragon\n- Naga Besar\nnot a rule\n").unwrap();
        let mine = Policy::load(&path);
        assert!(mine.holds("a Dragon") && mine.holds("naga") && !mine.holds("nabi"));
        std::fs::write(&path, Policy::standard_text()).unwrap();
        assert!(
            Policy::load(&path).holds("malaikat"),
            "the written default reads back"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_scene_is_kept_within_its_budget_most_important_first() {
        let mut many: Vec<Entity> = (0..12)
            .map(|n| entity(&format!("thing {n}"), "", Role::Background))
            .collect();
        if let Some(first) = many.get_mut(10) {
            first.role = Role::Lead;
            first.count = 900;
        }
        many.push(entity("  ", "", Role::Lead));
        let (kept, left_out) = budgeted(many);
        assert_eq!(kept.len(), MAX_KINDS);
        assert_eq!(left_out, 12 - MAX_KINDS);
        assert_eq!(kept.first().map(|e| e.name.as_str()), Some("thing 10"));
        assert_eq!(kept.first().map(|e| e.count), Some(MAX_COUNT));
        let long = entity(&"x".repeat(200), "", Role::Lead);
        assert_eq!(
            budgeted(vec![long])
                .0
                .first()
                .map(|e| e.name.chars().count()),
            Some(NAME)
        );
    }

    #[test]
    fn a_line_of_text_shows_everything_it_mentions_in_order() {
        assert_eq!(
            detect("Nuh membangun kapal raksasa, lalu hujan deras di atas pohon."),
            ["ship", "rain", "tree"]
        );
        assert_eq!(
            detect("Kapalnya besar. Kapal itu kuat!"),
            ["ship"],
            "once, with -nya cut"
        );
        assert_eq!(
            detect("Uang habis, gaji tipis, tabungan kosong"),
            ["money", "piggy_bank"]
        );
        assert!(detect("Sesuatu yang tidak ada").is_empty());
        assert!(detect("").is_empty());
    }

    #[test]
    fn a_text_speaks_of_water_weather_and_crowds() {
        assert_eq!(weather("Air bah menenggelamkan semuanya."), ["flood"]);
        assert!(
            weather("Kapal itu tenggelam.").is_empty(),
            "sinking is not a new flood"
        );
        assert_eq!(weather("Hujan deras dan langit gelap."), ["rain", "storm"]);
        assert_eq!(weather("Malam tiba, hujan reda"), ["rain", "night"]);
        assert!(weather("Ia bekerja dengan setia.").is_empty());
        assert!(crowd("Nuh berdakwah kepada kaum itu") && !crowd("Nuh berdakwah"));
    }

    #[test]
    fn a_text_can_say_water_went_down_or_something_went_under() {
        assert!(dried("Air mulai surut.") && !dried("Air naik."));
        assert!(sank("Kapal orang sombong itu tenggelam.") && !sank("Kapal berlayar."));
    }

    #[test]
    fn roles_are_read_leniently() {
        assert_eq!(Role::parse(" LEAD "), Role::Lead);
        assert_eq!(Role::parse("background"), Role::Background);
        assert_eq!(Role::parse("hero"), Role::Support);
    }
}
