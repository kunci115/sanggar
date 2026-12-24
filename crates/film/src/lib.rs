//! Scripted films, driven from Rust: the story is cut into beats of at most six words, every
//! thing a beat names must be built and present in its shot, and only then are the real
//! map, the voice, the captions and the final cut made. Blender (Python) only draws frames.

pub mod along;
pub mod assemble;
pub mod beats;
pub mod cli;
pub mod formula;
pub mod grade;
pub mod keys;
pub mod mapdata;
pub mod models;
pub mod music;
pub mod narrate;
pub mod objects;
pub mod osm;
pub mod osm_mesh;
pub mod osm_plan;
pub mod outline;
pub mod overlay;
pub mod overture;
pub mod recipe;
pub mod report;
mod sha1;
pub mod shape;
pub mod shoot;
pub mod solid;
pub mod steps;
pub mod terrain;
