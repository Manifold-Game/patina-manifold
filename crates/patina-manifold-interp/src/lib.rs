//! Manifold's engine, stubbed for the PIR interpreter (`patina_interp`), for tests:
//! what a test runs a module Manifold's backend linked against, with no engine.
//!
//! - [`scripted`]: a host for a linked module that answers every import as the
//!   engine would, or as the test says, and writes each down;
//! - [`creature`]: the entity a run is about, answering the prelude's creature
//!   members (its brain's memories, what it carries, what it sees).
//!
//! They moved out of `patina-interp` when the core and Manifold split: the
//! interpreter is the core's and names no host.

pub mod creature;
pub mod scripted;
