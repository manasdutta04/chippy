use std::{fmt, sync::Arc, time::Duration};

/// The largest text that syncs, in bytes of UTF-8.
pub const MAX_TEXT_BYTES: usize = 1024 * 1024;

/// A moment on this laptop's own clock, counted from an arbitrary start.
///
/// The clock must keep counting while the laptop sleeps, and must not follow changes to the
/// time of day. Moments from different laptops cannot be compared, which is why clips travel
/// with an age.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Time(pub Duration);

impl Time {
    /// How long ago `earlier` was, or zero if it is not in the past.
    pub fn since(self, earlier: Time) -> Duration {
        self.0.saturating_sub(earlier.0)
    }

    pub fn minus(self, age: Duration) -> Time {
        Time(self.0.saturating_sub(age))
    }
}

/// A laptop's public key.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LaptopId(pub [u8; 32]);

impl fmt::Debug for LaptopId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c, d, ..] = self.0;
        write!(f, "{a:02x}{b:02x}{c:02x}{d:02x}")
    }
}

/// Identifies one copy. `session` is random for each run of the app and `number` counts the
/// copies in it, so two clips from the same session can always be put in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ClipId {
    pub session: u64,
    pub number: u64,
}

/// What was copied. Images will be another variant.
#[derive(Clone, PartialEq, Eq)]
pub enum Body {
    Text(Arc<str>),
}

/// Never prints content, so a clip cannot reach a log by accident.
impl fmt::Debug for Body {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Body::Text(_) => f.write_str("Text(hidden)"),
        }
    }
}

/// Tells a clip apart from every other, whichever laptop it came from.
pub type ClipKey = (LaptopId, ClipId);

#[derive(Clone, Debug)]
pub struct Clip {
    pub id: ClipId,
    pub origin: LaptopId,
    pub copied_at: Time,
    /// One more than the highest order its laptop had seen. A copy made after another clip
    /// arrived always has a higher order than that clip, however close together they were.
    pub order: u64,
    pub body: Body,
}

impl Clip {
    pub fn key(&self) -> ClipKey {
        (self.origin, self.id)
    }
}
