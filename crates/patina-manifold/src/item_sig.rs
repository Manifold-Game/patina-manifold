//! What an item's unit keeps of its kind [O6; items-1]: whether it is carried, and
//! the rule each var's stacks merge by. Manifold's dialect fills it as it reads an
//! `item` declaration; the core keeps it on the unit ([`UnitSig::ext`]) and never
//! reads it.

use patina_sema::items::UnitSig;
use patina_syntax::TextRange;

/// What a stack merged from two holds of an item var [items-1, R2].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MergeRule {
    /// The value of the stack merged into.
    #[default]
    Keep,
    /// The count-weighted mean (a number).
    Mean,
    /// The smaller (a number).
    Min,
    /// The larger (a number).
    Max,
    /// Stacks whose values differ don't merge (a `sync var`).
    Equal,
}

impl MergeRule {
    pub fn word(self) -> &'static str {
        match self {
            MergeRule::Keep => "keep",
            MergeRule::Mean => "mean",
            MergeRule::Min => "min",
            MergeRule::Max => "max",
            MergeRule::Equal => "equal",
        }
    }
}

/// What an item's holder knows of it [O6; items-1]: kind data on an item's unit
/// ([`UnitSig::ext`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ItemSig {
    /// `item Lantern: Carried`: active anywhere in the holder's inventory.
    pub carried: bool,
    /// Each var's merge rule, by the var's index.
    pub merge: Vec<MergeRule>,
    /// The `item` word.
    pub keyword: TextRange,
}

impl patina_sema::kinds::KindData for ItemSig {
    fn shape(&self, what: &mut dyn std::hash::Hasher, places: &mut dyn std::hash::Hasher) {
        use std::hash::Hash;
        let (mut what, mut places) = (what, places);
        (self.carried, &self.merge).hash(&mut what);
        self.keyword.hash(&mut places);
    }
}

/// What an item's unit keeps of its kind ([`ItemSig`], its kind data).
pub trait ItemUnit {
    /// Its item kind's data, if it is an item [O6].
    fn item(&self) -> Option<&ItemSig>;
}

impl ItemUnit for UnitSig {
    fn item(&self) -> Option<&ItemSig> {
        self.ext.get()
    }
}
