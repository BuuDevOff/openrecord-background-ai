//! Removes, blurs or replaces the background behind a person, on this
//! computer only: the parts of the plugin, for its program, its tests and the
//! pictures of its listing.
//!
//! One picture goes through [`filter::Filter`]: it is made small
//! ([`small`]), handed to the one thread that runs the model ([`worker`]),
//! and drawn over its new background with the newest mask there is
//! ([`compose`]). The thread steadies each mask ([`steady`]) and fits it to
//! the edges of the picture ([`refine`]).

pub mod compose;
pub mod filter;
pub mod model;
pub mod refine;
pub mod serve;
pub mod settings;
pub mod small;
pub mod spare;
pub mod steady;
pub mod worker;
