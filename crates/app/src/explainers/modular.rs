//! Building a complex object from parts, like Lego: a capable agent splits it, each part is
//! photographed and meshed or built from a script, the whole is fitted together and judged.

use std::path::Path;

use serde_json::json;

use super::{
    ASSEMBLY_REVIEW_TASK, Explainers, MOST_REDRAWS, PART_PICTURE_TASK, PARTS_TASK, SCULPT_TASK,
    Verdict, Wanted, appraisal_in, appraisal_schema, code_in, sculpt_schema, tokens,
};
use crate::director::{Part, assembly_in, assembly_schema, parts_in, parts_schema};
use crate::recipes::Library;

/// The fewest parts that must be made for an assembly to be tried.
const LEAST_PARTS: usize = 3;

impl Explainers {
    /// Builds `want` from parts when a capable agent says it is a machine of many components:
    /// it plans the parts, each is made (from a picture the agent checks, or from a script),
    /// the whole is fitted together and shown to the agent, which may move parts, up to three
    /// times. Whether the object was kept. A simple object is left to the single script.
    ///
    /// # Complexity
    /// O(p) in the parts; the models and Blender dominate.
    pub(super) fn modular(&self, library: &Library, name: &str, want: &Wanted) -> bool {
        if !self.tools.deep() || !matches!(want.kind.as_str(), "object" | "building") {
            return false;
        }
        let about = format!(
            "Object: {} ({}), longest side about {:.2} m. How it looks: {}",
            want.name,
            want.english,
            f64::from(want.size_cm) / 100.0,
            want.about
        );
        let Some((true, mut parts)) = self
            .tools
            .write(PARTS_TASK, &about, &parts_schema())
            .ok()
            .and_then(|a| parts_in(&a))
        else {
            return false;
        };
        let work =
            std::env::temp_dir().join(format!("sanggar-modular-{}-{name}", std::process::id()));
        let mut notes = vec![format!("{} parts planned", parts.len())];
        let kept = self.fit_parts(library, name, want, &about, &work, &mut parts, &mut notes);
        let _ = std::fs::remove_dir_all(&work);
        self.note_review(&format!("{name}-modular"), &notes);
        kept
    }

    /// Makes every part, then fits and judges them.
    ///
    /// # Complexity
    /// O(p) in the parts; the models and Blender dominate.
    #[allow(clippy::too_many_arguments)]
    fn fit_parts(
        &self,
        library: &Library,
        name: &str,
        want: &Wanted,
        about: &str,
        work: &Path,
        parts: &mut Vec<Part>,
        notes: &mut Vec<String>,
    ) -> bool {
        if std::fs::create_dir_all(work).is_err() {
            return false;
        }
        parts.retain(|part| {
            let file = work.join(format!("{}.ply", part.name));
            let made = if part.photo {
                self.part_from_picture(part, about, &file, notes)
            } else {
                self.part_from_script(part, about, &file, notes)
            };
            notes.push(format!(
                "{}: {}",
                part.name,
                if made { "made" } else { "failed" }
            ));
            made
        });
        if parts.len() < LEAST_PARTS {
            return false;
        }
        for round in 1..=MOST_REDRAWS {
            let manifest = work.join("manifest.json");
            let listed: Vec<_> = parts
                .iter()
                .map(|p| {
                    json!({ "file": format!("{}.ply", p.name), "remap": p.photo,
                        "center": p.center, "size": p.size })
                })
                .collect();
            let whole = work.join("whole.ply");
            let fitted = std::fs::write(&manifest, json!({ "parts": listed }).to_string())
                .map_err(|e| e.to_string())
                .and_then(|()| self.tools.assemble(&manifest, &whole));
            if let Err(why) = fitted {
                notes.push(format!("round {round}: could not fit: {why}"));
                return false;
            }
            let views = work.join(format!("views{round}"));
            let boxes: Vec<String> = parts
                .iter()
                .map(|p| format!("{} center {:?} size {:?}", p.name, p.center, p.size))
                .collect();
            let ask = format!("{about}\nParts (metres): {}", boxes.join("; "));
            let judged = self.tools.views(&whole, &views).ok().and_then(|seen| {
                self.tools
                    .look(ASSEMBLY_REVIEW_TASK, &ask, &seen, &assembly_schema())
                    .ok()
                    .and_then(|a| assembly_in(&a))
            });
            notes.push(format!("round {round}: {judged:?}"));
            match judged {
                // Content, or no agent to look: the assembly stands.
                Some((Verdict::Keep, ..)) | None => {
                    let words = tokens(&format!("{} {}", want.english, want.name));
                    return library.put_mesh(name, words, want.size_cm, &whole).is_ok();
                }
                Some((Verdict::Drop, ..)) => return false,
                Some((_, _, moves)) if round < MOST_REDRAWS => {
                    for (moved, center, size) in moves {
                        if let Some(part) = parts.iter_mut().find(|p| p.name == moved) {
                            part.center = center;
                            part.size = size;
                        }
                    }
                }
                Some(_) => return false,
            }
        }
        false
    }

    /// A part drawn alone, checked by the agent (which may have it drawn again, up to three
    /// times) and made into a mesh at `file`.
    ///
    /// # Complexity
    /// O(1) in the part; the models dominate.
    fn part_from_picture(
        &self,
        part: &Part,
        about: &str,
        file: &Path,
        notes: &mut Vec<String>,
    ) -> bool {
        let Some(draw) = &self.drawer else {
            return false;
        };
        let mut fix = String::new();
        for turn in 1..=MOST_REDRAWS {
            let prompt = format!(
                "{}, {fix} single object, product photo, centered, plain pure white background, soft studio light",
                part.draw
            );
            let Ok(picture) = draw(&prompt) else {
                return false;
            };
            let ask = format!("{about}\nThe part: {} ({})", part.name, part.draw);
            let judged = self
                .tools
                .look(
                    PART_PICTURE_TASK,
                    &ask,
                    std::slice::from_ref(&picture),
                    &appraisal_schema(),
                )
                .ok()
                .and_then(|a| appraisal_in(&a));
            match judged {
                Some((Verdict::Redraw | Verdict::Drop, flaw, more)) => {
                    notes.push(format!("{} try {turn}: {flaw}", part.name));
                    if turn == MOST_REDRAWS {
                        return false;
                    }
                    fix = format!("{more},");
                }
                _ => return self.tools.shape(&picture, file).is_ok(),
            }
        }
        false
    }

    /// A part built from a script in the shared frame, fixed once if the script fails.
    ///
    /// # Complexity
    /// O(1) in the part; the model and Blender dominate.
    fn part_from_script(
        &self,
        part: &Part,
        about: &str,
        file: &Path,
        notes: &mut Vec<String>,
    ) -> bool {
        let mut feedback = String::new();
        for _ in 0..2 {
            let ask = format!(
                "{about}\nBuild ONLY this part of it: {} ({}). Exception to the rules above: \
                 do not centre it or stand it on the ground; keep the shared frame, in metres, \
                 with its bounding box centred on {:?} and of size {:?}.{feedback}",
                part.name, part.draw, part.center, part.size
            );
            let Some(code) = self
                .tools
                .write(SCULPT_TASK, &ask, &sculpt_schema())
                .ok()
                .and_then(|a| code_in(&a))
            else {
                return false;
            };
            match self.tools.sculpt(&code, file) {
                Ok(()) => return true,
                Err(why) => {
                    notes.push(format!("{}: script failed: {why}", part.name));
                    feedback = format!("\n\nYour previous script:\n{code}\nIt failed with: {why}");
                }
            }
        }
        false
    }
}
