//! Transcription en continu.

use anyhow::{Context, Result};
use magneto_core::fusion::{phrase_from_tokens, Phrase};
use magneto_core::MODEL_RATE;
use sherpa_onnx::{OnlineRecognizer, OnlineRecognizerConfig, OnlineStream};
use std::path::Path;
use std::sync::Arc;

pub const MODEL_FILES: [&str; 4] = ["encoder.onnx", "decoder.onnx", "joiner.onnx", "tokens.txt"];

pub fn load(dir: &Path, threads: i32) -> Result<OnlineRecognizer> {
    // sherpa-onnx peut arrêter le programme sur un fichier absent : on vérifie avant.
    for name in MODEL_FILES {
        let size = std::fs::metadata(dir.join(name)).with_context(|| format!("modèle absent : {name}"))?.len();
        anyhow::ensure!(size > 0, "modèle vide : {name}");
    }
    let file = |i: usize| Some(dir.join(MODEL_FILES[i]).to_string_lossy().into_owned());
    let mut c = OnlineRecognizerConfig::default();
    c.model_config.transducer.encoder = file(0);
    c.model_config.transducer.decoder = file(1);
    c.model_config.transducer.joiner = file(2);
    c.model_config.tokens = file(3);
    c.model_config.num_threads = threads;
    c.decoding_method = Some("greedy_search".into());
    c.enable_endpoint = true;
    c.rule1_min_trailing_silence = 2.4;
    c.rule2_min_trailing_silence = 0.8;
    c.rule3_min_utterance_length = 30.0;
    OnlineRecognizer::create(&c).context("le modèle de transcription ne se charge pas")
}

/// Kroko écrit chaque mot environ un quart de seconde après son début réel.
const LAG_MS: f32 = 240.0;

pub struct Transcriber {
    recognizer: Arc<OnlineRecognizer>,
    stream: OnlineStream,
    fed: u64,
}

impl Transcriber {
    pub fn new(recognizer: Arc<OnlineRecognizer>) -> Self {
        let stream = recognizer.create_stream();
        Self { recognizer, stream, fed: 0 }
    }

    fn phrase(&self) -> Phrase {
        let Some(r) = self.recognizer.get_result(&self.stream) else { return Phrase::default() };
        let base = r.start_time.unwrap_or(0.0);
        let end = self.fed * 1000 / u64::from(MODEL_RATE);
        let times: Vec<u64> = r.timestamps.unwrap_or_default().iter()
            .map(|t| ((((t + base) * 1000.0) - LAG_MS).max(0.0) as u64).min(end)).collect();
        let mut p = phrase_from_tokens(&r.tokens, &times);
        p.words.iter_mut().for_each(|w| w.end_ms = w.end_ms.min(end));
        p
    }

    /// Donne du son. Rend les phrases terminées.
    pub fn push(&mut self, samples: &[f32]) -> Vec<Phrase> {
        self.stream.accept_waveform(MODEL_RATE as i32, samples);
        self.fed += samples.len() as u64;
        self.drain()
    }

    fn drain(&mut self) -> Vec<Phrase> {
        let mut out = Vec::new();
        while self.recognizer.is_ready(&self.stream) {
            self.recognizer.decode(&self.stream);
            if self.recognizer.is_endpoint(&self.stream) {
                let phrase = self.phrase();
                if !phrase.words.is_empty() {
                    out.push(phrase);
                }
                self.recognizer.reset(&self.stream);
            }
        }
        out
    }

    /// Texte provisoire de la phrase en cours.
    pub fn partial(&self) -> String {
        self.phrase().words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
    }

    /// Fin du son : le modèle attend un bloc complet, on le remplit de silence.
    pub fn finish(mut self) -> Vec<Phrase> {
        self.stream.accept_waveform(MODEL_RATE as i32, &vec![0.0; MODEL_RATE as usize * 2]);
        self.stream.input_finished();
        let mut out = self.drain();
        let rest = self.phrase();
        if !rest.words.is_empty() {
            out.push(rest);
        }
        out
    }
}
