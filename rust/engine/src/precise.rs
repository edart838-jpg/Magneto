//! Seconde passe : le modèle précis (Parakeet) relit tout l'enregistrement.

use anyhow::{Context, Result};
use magneto_core::fusion::{phrase_from_tokens, Phrase};
use magneto_core::MODEL_RATE;
use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig};
use std::path::Path;

pub const MODEL_FILES: [&str; 4] = ["encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"];

pub fn load(dir: &Path, threads: i32) -> Result<OfflineRecognizer> {
    for name in MODEL_FILES {
        let size = std::fs::metadata(dir.join(name)).with_context(|| format!("modèle précis absent : {name}"))?.len();
        anyhow::ensure!(size > 0, "modèle précis vide : {name}");
    }
    let file = |i: usize| Some(dir.join(MODEL_FILES[i]).to_string_lossy().into_owned());
    let mut c = OfflineRecognizerConfig::default();
    c.model_config.transducer.encoder = file(0);
    c.model_config.transducer.decoder = file(1);
    c.model_config.transducer.joiner = file(2);
    c.model_config.tokens = file(3);
    c.model_config.model_type = Some("nemo_transducer".into());
    c.model_config.num_threads = threads;
    c.decoding_method = Some("greedy_search".into());
    OfflineRecognizer::create(&c).context("le modèle précis ne se charge pas")
}

/// Transcrit un morceau qui commence à `offset_ms` dans l'enregistrement.
pub fn transcribe(recognizer: &OfflineRecognizer, sound: &[f32], offset_ms: u64) -> Result<Phrase> {
    let stream = recognizer.create_stream();
    stream.accept_waveform(MODEL_RATE as i32, sound);
    recognizer.decode(&stream);
    let r = stream.get_result().context("le modèle précis n'a rien rendu")?;
    let end = offset_ms + sound.len() as u64 * 1000 / u64::from(MODEL_RATE);
    let times: Vec<u64> = r.timestamps.unwrap_or_default().iter()
        .map(|t| (offset_ms + (t.max(0.0) * 1000.0) as u64).min(end)).collect();
    anyhow::ensure!(times.len() == r.tokens.len(), "le modèle précis n'a pas daté les mots");
    let mut p = phrase_from_tokens(&r.tokens, &times);
    p.words.iter_mut().for_each(|w| w.end_ms = w.end_ms.min(end));
    // Chaque morceau commence dans un silence : son premier mot est entier.
    p.continues = false;
    Ok(p)
}
