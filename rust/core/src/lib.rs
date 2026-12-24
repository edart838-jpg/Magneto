//! Logique de Magnéto qui ne dépend ni d'Android ni d'un modèle d'IA.
//! Tout ce module se teste sur un PC.

pub mod analysis;
pub mod audio;
pub mod export;
pub mod fusion;
pub mod m4a;
pub mod segment;
pub mod state;
pub mod store;

/// Cadence attendue par les modèles.
pub const MODEL_RATE: u32 = 16_000;
