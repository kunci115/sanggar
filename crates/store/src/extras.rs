//! The optional parts of a request, kept as JSON in one column.

use sanggar_core::job::{Init, Lora, Request};
use serde_json::{Value, json};

/// The column value; `NULL` for a plain request.
///
/// # Complexity
/// O(l) for l adapters.
pub fn encode(request: &Request) -> Option<String> {
    if request.init.is_none() && request.loras.is_empty() && request.frames == 1 {
        return None;
    }
    let init = request
        .init
        .as_ref()
        .map(|i| json!({ "image": i.image, "mask": i.mask, "strength": i.strength }));
    let loras: Vec<Value> = request
        .loras
        .iter()
        .map(|l| json!([l.name, l.weight]))
        .collect();
    Some(json!({ "init": init, "loras": loras, "frames": request.frames }).to_string())
}

/// Fills in `request` from the column value.
///
/// # Complexity
/// O(n) in the length of the value.
pub fn decode(column: Option<String>, request: &mut Request) {
    let Some(value) = column.and_then(|text| serde_json::from_str::<Value>(&text).ok()) else {
        return;
    };
    request.frames = value
        .get("frames")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(1);
    request.init = value.get("init").and_then(|init| {
        Some(Init {
            image: init.get("image")?.as_str()?.to_owned(),
            mask: init.get("mask").and_then(Value::as_str).map(str::to_owned),
            strength: u8::try_from(init.get("strength")?.as_u64()?).ok()?,
        })
    });
    request.loras = value
        .get("loras")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|pair| {
            Some(Lora {
                name: pair.get(0)?.as_str()?.to_owned(),
                weight: i16::try_from(pair.get(1)?.as_i64()?).ok()?,
            })
        })
        .collect();
}
