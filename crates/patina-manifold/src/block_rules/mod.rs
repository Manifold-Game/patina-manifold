//! Blocks [B1, B2]: what the checker knows of a block's definition.
//!
//! A block type's state lives in its definition, not in its script: the
//! `properties` of its data file, where its collision, looks, light and loot
//! switch on them (`states: [(when: (props: {…}), …)]` and a model's parts' `when`,
//! blocks E6). A script reads and changes them as `block.stage`, typed from the
//! definition. Its settings' values are the definition's too (`settings: { … }`),
//! checked against the script's declarations.
//!
//! The host's backend reads the files (Manifold's reads its `block_defs`): this holds
//! only what it found, so the checker needs no file format. Of a definition the
//! checker reads `name`, `properties`, `settings`, `traits`, and the `when`s and
//! loot tables of its states and its model's parts; the engine is the authority on
//! everything else in the file.
//!
//! These are Manifold's dialect's rules ([`crate::dialect`]), with those over the
//! whole mod (a timer's world check, and property ranges in a body). The core keeps
//! a mod's block definitions as asset data ([`BlockDefs`], on its
//! [`patina_sema::items::Assets`]) and a block's unit's as kind data ([`BlockSig`],
//! [`patina_sema::kinds`]), and never reads either.

mod defs;
mod rules;
mod timers;

pub use defs::*;
pub use rules::*;
pub use timers::*;
