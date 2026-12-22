//! The clip model and the rules for which clip wins.
//!
//! Nothing here touches a clipboard, a network or a clock. Callers pass in what happened and
//! when, and carry out the [`Action`]s that come back.

mod clip;
mod engine;
mod look;
mod rules;

pub use clip::{Body, Clip, ClipId, ClipKey, LaptopId, MAX_TEXT_BYTES, Time};
pub use engine::{Action, Engine, HISTORY_LIMIT, LocalChange};
pub use look::{Kind, Look};
pub use rules::{App, Rules, clean_name};
