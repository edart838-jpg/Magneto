//! Moteur de Magnéto : reçoit le son du micro, l'écrit, le transcrit et sépare les voix.

pub mod api;
pub mod asr;
pub mod kroko;
pub mod models;
pub mod precise;
pub mod session;
pub mod voices;

pub use session::{Engine, Options};
