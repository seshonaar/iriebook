//! Re-export of the durable assessment shapes.
//!
//! The shapes and their own invariants live in `utilities::assessment` so `resource_access` never
//! depends on `engines`. The gate (`assessment_verification`) and the prompt policy remain engine
//! modules because they need engine traits.

pub use crate::utilities::assessment::*;
