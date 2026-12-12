//! The object keeper: it reads what the narration says, finds the things it names and gives
//! each a drawing and a proper place, so a line about a fish shows a fish and not only a face.

/// Where a thing belongs in a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// In the hand of the person in the picture.
    Held,
    /// On the ground beside them.
    Ground,
    /// In the air above.
    Air,
}

/// A thing the narration can name, with its drawing in a box of 100 by 100.
pub struct Thing {
    /// The English name, for tests and notes.
    pub name: &'static str,
    /// Where it belongs.
    pub place: Place,
    /// Whether it may lie on bare land when nobody holds it (a fish may not).
    pub on_land: bool,
    /// The words, in Indonesian and English, that name it.
    words: &'static [&'static str],
    /// Its drawing: flat shapes with the same dark outline as everything else.
    pub art: &'static str,
}

/// Every thing the keeper knows.
pub static THINGS: [Thing; 11] = [
    Thing {
        name: "fish",
        place: Place::Held,
        on_land: false,
        words: &["ikan", "ikannya", "fish", "fishes"],
        art: r##"<ellipse cx="46" cy="50" rx="32" ry="18" fill="#e07a3f"/><polygon points="76,50 98,32 98,68" fill="#c9602b"/><path d="M30,50 Q46,60 62,50" fill="none" stroke-width="2"/><circle cx="29" cy="46" r="3.5" fill="#1b1210" stroke="none"/>"##,
    },
    Thing {
        name: "net",
        place: Place::Held,
        on_land: true,
        words: &["jaring", "jaringnya", "jala", "net", "nets"],
        art: r##"<path d="M8,20 Q50,105 92,20 Z" fill="#d8cfae" fill-opacity="0.35"/><path d="M26,40 H74 M34,58 H66 M43,74 H57 M34,22 Q38,60 50,88 M66,22 Q62,60 50,88 M50,22 V88" fill="none" stroke-width="2"/><line x1="6" y1="20" x2="94" y2="20" stroke-width="5"/>"##,
    },
    Thing {
        name: "basket",
        place: Place::Ground,
        on_land: true,
        words: &["keranjang", "bakul", "basket", "baskets"],
        art: r##"<path d="M14,46 H86 L76,92 H24 Z" fill="#b98545"/><path d="M28,46 Q50,0 72,46" fill="none" stroke-width="4"/><path d="M20,62 H80 M23,78 H77" fill="none" stroke-width="2"/>"##,
    },
    Thing {
        name: "bird",
        place: Place::Air,
        on_land: true,
        words: &["burung", "camar", "bird", "birds", "gull", "seagull"],
        art: r##"<path d="M6,54 Q28,18 50,54 Q72,18 94,54" fill="none" stroke-width="6"/>"##,
    },
    Thing {
        name: "chest",
        place: Place::Ground,
        on_land: true,
        words: &["peti", "petinya", "chest", "treasure"],
        art: r##"<circle cx="50" cy="60" r="46" fill="#f4c26b" fill-opacity="0.35" stroke="none"/><rect x="12" y="42" width="76" height="46" rx="4" fill="#8a5a34"/><path d="M12,42 Q50,8 88,42 Z" fill="#a46d3e"/><rect x="43" y="54" width="14" height="16" rx="2" fill="#f4c26b"/>"##,
    },
    Thing {
        name: "lantern",
        place: Place::Held,
        on_land: true,
        words: &["lentera", "lampu", "lantern", "lamp", "obor"],
        art: r##"<path d="M38,30 Q50,4 62,30" fill="none" stroke-width="4"/><rect x="32" y="30" width="36" height="46" rx="6" fill="#f4c26b"/><rect x="30" y="76" width="40" height="9" rx="2" fill="#5a4636"/>"##,
    },
    Thing {
        name: "umbrella",
        place: Place::Held,
        on_land: true,
        words: &["payung", "umbrella"],
        art: r##"<path d="M6,52 Q50,-14 94,52 Z" fill="#7a3b32"/><path d="M50,52 V86 Q50,96 41,91" fill="none" stroke-width="4"/>"##,
    },
    Thing {
        name: "coin",
        place: Place::Held,
        on_land: true,
        words: &["koin", "uang", "coin", "coins", "money"],
        art: r##"<circle cx="50" cy="50" r="32" fill="#f4c26b"/><circle cx="50" cy="50" r="19" fill="none" stroke-width="2"/>"##,
    },
    Thing {
        name: "book",
        place: Place::Held,
        on_land: true,
        words: &["buku", "bukunya", "book", "books"],
        art: r##"<rect x="20" y="22" width="60" height="58" rx="3" fill="#3b4f73"/><rect x="26" y="28" width="48" height="46" fill="#f1e7d0" stroke="none"/><line x1="50" y1="22" x2="50" y2="80" stroke-width="2"/>"##,
    },
    Thing {
        name: "scarecrow",
        place: Place::Ground,
        on_land: true,
        words: &["orangan", "scarecrow", "scarecrows"],
        art: r##"<line x1="50" y1="36" x2="50" y2="98" stroke-width="5"/><line x1="12" y1="54" x2="88" y2="54" stroke-width="5"/><path d="M34,50 L50,40 L66,50 L62,80 H38 Z" fill="#b5532f"/><circle cx="50" cy="26" r="13" fill="#e3c27a"/><path d="M30,22 H70 L50,0 Z" fill="#6b4a2b"/><path d="M12,54 l-6,16 M88,54 l6,16" fill="none" stroke-width="3"/>"##,
    },
    Thing {
        name: "cigarette",
        place: Place::Held,
        on_land: true,
        words: &[
            "rokok",
            "rokoknya",
            "merokok",
            "cigarette",
            "cigarettes",
            "smoking",
        ],
        art: r##"<rect x="8" y="44" width="68" height="11" rx="3" fill="#f1e7d0"/><rect x="76" y="44" width="14" height="11" rx="3" fill="#e0662b"/><path d="M92,40 Q80,24 92,12 Q104,0 92,-12" fill="none" stroke="#c9c4be" stroke-width="3"/>"##,
    },
];

/// The things `line` names, in the order it names them, at most two.
///
/// # Complexity
/// O(w k) for w words and k known words.
#[must_use]
pub fn keep(line: &str) -> Vec<&'static Thing> {
    let lowered = line.to_lowercase();
    let mut found: Vec<&'static Thing> = Vec::new();
    for word in lowered.split(|c: char| !c.is_alphabetic()) {
        if let Some(thing) = THINGS.iter().find(|t| t.words.contains(&word))
            && !found.iter().any(|f| f.name == thing.name)
        {
            found.push(thing);
        }
    }
    found.truncate(2);
    found
}

/// A thing the story writer drew itself, for what the built-in list does not have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn {
    /// The name, for notes.
    pub name: String,
    /// Where it belongs.
    pub place: Place,
    /// Whether it may lie on bare land when nobody holds it.
    pub on_land: bool,
    /// The words that name it in the language of the story, lower case.
    pub words: Vec<String>,
    /// Its drawing in a box of 100 by 100, already made safe by `sanitize`.
    pub art: String,
}

/// A thing to draw, built in or drawn by the writer.
#[derive(Clone, Copy, Debug)]
pub struct Kept<'a> {
    /// Where it belongs.
    pub place: Place,
    /// Whether it may lie on bare land when nobody holds it.
    pub on_land: bool,
    /// Its drawing.
    pub art: &'a str,
}

/// The things `line` names, at most two: the writer's own drawings first, since they were made
/// for this story, then the built-in ones.
///
/// # Complexity
/// O(w (k + d)) for w words, k built-in words and d drawn objects.
#[must_use]
pub fn kept<'a>(line: &str, drawn: &'a [Drawn]) -> Vec<Kept<'a>> {
    let lowered = line.to_lowercase();
    let mut found: Vec<Kept<'a>> = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for word in lowered.split(|c: char| !c.is_alphabetic()) {
        if let Some(own) = drawn.iter().find(|d| d.words.iter().any(|w| w == word))
            && !seen.contains(&own.name.as_str())
        {
            seen.push(&own.name);
            found.push(Kept {
                place: own.place,
                on_land: own.on_land,
                art: &own.art,
            });
        }
    }
    for thing in keep(line) {
        if found.len() >= 2 {
            break;
        }
        if !seen.contains(&thing.name) {
            seen.push(thing.name);
            found.push(Kept {
                place: thing.place,
                on_land: thing.on_land,
                art: thing.art,
            });
        }
    }
    found.truncate(2);
    found
}
