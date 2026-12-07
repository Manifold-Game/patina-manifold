//! Manifold's surface marks: whether predicted code in another mod may call a
//! function [K3; base-lib-4].
//!
//! The profile declares the marks (`surface.json`'s `marks`); the core writes them
//! before a `pub fn`'s signature on the mod's interface (`@predicted pub fn …`) from
//! what the dialect works out (`ModOutputs::marks`), reads them back into a
//! dependency's `FnSig::marks`, and grades a release that loses one as breaking.

/// The mark of a function predicted code in another mod may call on the caller's
/// own body.
pub const PREDICTED: &str = "predicted";

/// The mark of one it may call so, given the caller's own body as its first
/// parameter.
pub const PREDICTED_ON_FIRST: &str = "predicted_on_its_first";

/// Whether predicted code may call a dependency's function, on the caller's own
/// body [K3; base-lib-4].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Predictable {
    /// Only inside `server { }`.
    #[default]
    No,
    /// Anywhere in predicted code, called on the caller's own body.
    Yes,
    /// So, and given the caller's own body as its first parameter (an `extend`'s
    /// `self`, its receiver): it asks the press's reaction for something there
    /// (`start(…)` on `Motions`, `user.start_cooldown(…)`).
    OnFirst,
}

impl Predictable {
    /// What a function's surface marks say.
    pub fn of_marks(marks: &[String]) -> Predictable {
        if marks.iter().any(|m| m == PREDICTED_ON_FIRST) {
            Predictable::OnFirst
        } else if marks.iter().any(|m| m == PREDICTED) {
            Predictable::Yes
        } else {
            Predictable::No
        }
    }

    /// The surface marks that say it.
    pub fn marks(self) -> Vec<String> {
        match self {
            Predictable::No => Vec::new(),
            Predictable::Yes => vec![PREDICTED.to_string()],
            Predictable::OnFirst => vec![PREDICTED_ON_FIRST.to_string()],
        }
    }
}

/// Whether the mod's function `qualified` is one predicted code in another mod may
/// call, by the marks the build gave its functions (`LinkInput::marks`): declared
/// so to the engine.
pub fn predicted(marks: &std::collections::BTreeMap<String, Vec<String>>, qualified: &str) -> bool {
    marks
        .get(qualified)
        .is_some_and(|m| Predictable::of_marks(m) != Predictable::No)
}
