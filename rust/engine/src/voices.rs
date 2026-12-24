//! Qui parle : estimation en direct, puis passe précise après l'arrêt.

use anyhow::{Context, Result};
use magneto_core::fusion::Span;
use magneto_core::MODEL_RATE;
use sherpa_onnx::{
    FastClusteringConfig, OfflineSpeakerDiarization, OfflineSpeakerDiarizationConfig,
    OfflineSpeakerSegmentationModelConfig, OfflineSpeakerSegmentationPyannoteModelConfig,
    SpeakerEmbeddingExtractor, SpeakerEmbeddingExtractorConfig,
};
use std::path::Path;

const RATE: usize = MODEL_RATE as usize;
/// La passe précise travaille par tranches de 10 minutes : la mémoire reste stable.
const WINDOW: usize = 600 * RATE;
/// Son utilisé pour l'empreinte d'une voix.
const ENOUGH: usize = 20 * RATE;
/// Empreinte trop peu fiable en dessous.
const SHORTEST: usize = RATE;

pub struct Voices {
    embedder: SpeakerEmbeddingExtractor,
    diarizer: OfflineSpeakerDiarization,
}

fn existing(dir: &Path, name: &str) -> Result<String> {
    let path = dir.join(name);
    anyhow::ensure!(std::fs::metadata(&path).is_ok_and(|m| m.len() > 0), "modèle absent : {name}");
    Ok(path.to_string_lossy().into_owned())
}

impl Voices {
    pub fn load(dir: &Path, threads: i32) -> Result<Self> {
        let embedding = SpeakerEmbeddingExtractorConfig {
            model: Some(existing(dir, "embedding.onnx")?),
            num_threads: threads,
            ..Default::default()
        };
        let diarizer = OfflineSpeakerDiarization::create(&OfflineSpeakerDiarizationConfig {
            segmentation: OfflineSpeakerSegmentationModelConfig {
                pyannote: OfflineSpeakerSegmentationPyannoteModelConfig {
                    model: Some(existing(dir, "segmentation.onnx")?),
                    ..Default::default()
                },
                num_threads: threads,
                ..Default::default()
            },
            embedding: embedding.clone(),
            clustering: FastClusteringConfig { num_clusters: -1, threshold: CLUSTER_DISTANCE, ..Default::default() },
            min_duration_on: 0.2,
            min_duration_off: 0.5,
        })
        .context("le modèle de séparation des voix ne se charge pas")?;
        let embedder = SpeakerEmbeddingExtractor::create(&embedding).context("le modèle d'empreinte ne se charge pas")?;
        Ok(Self { embedder, diarizer })
    }

    pub fn embed(&self, samples: &[f32]) -> Option<Vec<f32>> {
        if samples.len() < SHORTEST {
            return None;
        }
        let stream = self.embedder.create_stream()?;
        stream.accept_waveform(MODEL_RATE as i32, samples);
        stream.input_finished();
        if !self.embedder.is_ready(&stream) {
            return None;
        }
        self.embedder.compute(&stream).map(unit)
    }

    /// Tours de parole de tout l'enregistrement. `read(début, longueur)` donne le son.
    pub fn spans(
        &self,
        total: usize,
        mut read: impl FnMut(usize, usize) -> Result<Vec<f32>>,
        mut progress: impl FnMut(f32),
    ) -> Result<Vec<Span>> {
        let mut known = Clusters::new(SAME_VOICE_LONG);
        let mut out = Vec::new();
        let mut from = 0;
        while from < total {
            // Pas de tranche finale minuscule : elle rejoint la précédente.
            let len = if total - from < WINDOW * 3 / 2 { total - from } else { WINDOW };
            let samples = read(from, len)?;
            let result = self.diarizer.process_with_callback(&samples, |done, all| {
                progress((from as f32 + len as f32 * done as f32 / all.max(1) as f32) / total as f32);
            });
            // Une tranche silencieuse ne donne aucun tour.
            let segments = result.map(|r| r.sort_by_start_time()).unwrap_or_default();
            let mut names: Vec<(i32, u32)> = Vec::new();
            for s in &segments {
                if names.iter().any(|n| n.0 == s.speaker) {
                    continue;
                }
                let mut voice = Vec::with_capacity(ENOUGH);
                for t in segments.iter().filter(|t| t.speaker == s.speaker) {
                    let a = ((t.start * RATE as f32) as usize).min(len);
                    let b = ((t.end * RATE as f32) as usize).clamp(a, len);
                    voice.extend_from_slice(&samples[a..b.min(a + ENOUGH - voice.len())]);
                    if voice.len() == ENOUGH {
                        break;
                    }
                }
                // Deux voix d'une même tranche restent distinctes, sauf ressemblance évidente.
                let taken: Vec<u32> = names.iter().map(|n| n.1).collect();
                let id = known.place(self.embed(&voice), &taken);
                names.push((s.speaker, id));
            }
            let base = (from / (RATE / 1000)) as u64;
            out.extend(segments.iter().map(|s| Span {
                speaker: names.iter().find(|n| n.0 == s.speaker).map_or(0, |n| n.1),
                start_ms: base + (s.start * 1000.0) as u64,
                end_ms: base + (s.end * 1000.0) as u64,
            }));
            from += len;
        }
        progress(1.0);
        Ok(out)
    }
}

/// Distance de regroupement de pyannote + CAM++.
const CLUSTER_DISTANCE: f32 = 0.5;
/// Ressemblance minimale pour reconnaître une voix sur une phrase, puis sur 20 s de son.
pub const SAME_VOICE_SHORT: f32 = 0.45;
const SAME_VOICE_LONG: f32 = 0.55;
/// Au-delà, c'est la même personne, même si pyannote l'a comptée deux fois.
/// Mesuré avec `examples/voix.rs` : doublons au-dessus de 0,8, personnes différentes sous 0,45.
const CERTAIN: f32 = 0.65;

fn unit(mut v: Vec<f32>) -> Vec<f32> {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
    v.iter_mut().for_each(|x| *x /= norm);
    v
}

pub fn similarity(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Voix déjà entendues, reconnues au fil de l'eau.
pub struct Clusters {
    threshold: f32,
    sums: Vec<Vec<f32>>,
    last: u32,
}

impl Clusters {
    pub fn new(threshold: f32) -> Self {
        Self { threshold, sums: Vec::new(), last: 0 }
    }

    /// Numéro de la voix. Sans empreinte, on garde la dernière voix entendue.
    pub fn place(&mut self, voice: Option<Vec<f32>>, taken: &[u32]) -> u32 {
        let Some(voice) = voice else {
            if !taken.contains(&self.last) {
                return self.last;
            }
            self.sums.push(Vec::new());
            return self.sums.len() as u32 - 1;
        };
        let best = self
            .sums
            .iter()
            .enumerate()
            .filter(|(_, sum)| !sum.is_empty())
            .map(|(i, sum)| (i, similarity(&unit(sum.clone()), &voice)))
            .filter(|(i, score)| *score >= CERTAIN || !taken.contains(&(*i as u32)))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        self.last = match best {
            Some((i, score)) if score >= self.threshold => {
                self.sums[i].iter_mut().zip(&voice).for_each(|(s, v)| *s += v);
                i as u32
            }
            _ => {
                self.sums.push(voice);
                self.sums.len() as u32 - 1
            }
        };
        self.last
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voices_are_recognised_and_kept_apart() {
        let mut c = Clusters::new(0.5);
        let (a, b) = (vec![1.0, 0.1, 0.0], vec![0.0, 1.0, 0.1]);
        assert_eq!(c.place(Some(unit(a.clone())), &[]), 0);
        assert_eq!(c.place(Some(unit(b)), &[]), 1);
        assert_eq!(c.place(None, &[]), 1);
        assert_eq!(c.place(Some(unit(a.clone())), &[]), 0);
        assert_eq!(c.place(Some(unit(a)), &[0]), 0);
        assert_eq!(c.place(Some(unit(vec![1.0, 1.0, 0.0])), &[0, 1]), 0);
        assert_eq!(c.place(Some(unit(vec![1.0, 1.0, 5.0])), &[0, 1]), 2);
    }
}
