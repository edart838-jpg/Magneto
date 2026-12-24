//! Modèles en mémoire. L'enregistrement n'attend jamais leur chargement.

use crate::{asr, precise, voices::Voices};
use anyhow::{bail, Result};
use sherpa_onnx::{OfflineRecognizer, OnlineRecognizer};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

#[derive(Default)]
struct Slot {
    asr: Option<(String, Arc<OnlineRecognizer>)>,
    voices: Option<Arc<Voices>>,
    precise: Option<Arc<OfflineRecognizer>>,
    error: Option<String>,
}

#[derive(Default)]
pub struct Models {
    slot: Mutex<Slot>,
    changed: Condvar,
}

impl Models {
    fn slot(&self) -> MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `dir` contient `<langue>/` et, si besoin, `voices/`.
    /// Les fichiers peuvent être effacés dès le retour : tout est en mémoire.
    pub fn load(&self, dir: &Path, language: &str, with_voices: bool) -> Result<()> {
        let (need_asr, need_voices) = {
            let s = self.slot();
            (s.asr.as_ref().is_none_or(|a| a.0 != language), with_voices && s.voices.is_none())
        };
        let result = (|| {
            let asr = need_asr.then(|| asr::load(&dir.join(language), 2)).transpose()?;
            let voices = need_voices.then(|| Voices::load(&dir.join("voices"), 2)).transpose()?;
            Ok((asr, voices))
        })();
        let mut s = self.slot();
        let out = match result {
            Ok((asr, voices)) => {
                if let Some(a) = asr {
                    s.asr = Some((language.to_owned(), Arc::new(a)));
                }
                if let Some(v) = voices {
                    s.voices = Some(Arc::new(v));
                }
                s.error = None;
                Ok(())
            }
            Err(e) => {
                s.error = Some(format!("{e:#}"));
                Err(e)
            }
        };
        self.changed.notify_all();
        out
    }

    pub fn has(&self, language: &str, with_voices: bool) -> bool {
        let s = self.slot();
        s.asr.as_ref().is_some_and(|a| a.0 == language) && (!with_voices || s.voices.is_some())
    }

    pub fn error(&self) -> Option<String> {
        self.slot().error.clone()
    }

    pub fn clear_error(&self) {
        self.slot().error = None;
    }

    /// Attend le modèle. `give_up` permet d'abandonner.
    pub fn wait(&self, language: &str, with_voices: bool, give_up: impl Fn() -> bool) -> Result<(Arc<OnlineRecognizer>, Option<Arc<Voices>>)> {
        let mut s = self.slot();
        loop {
            if let Some((lang, asr)) = &s.asr {
                if lang == language && (!with_voices || s.voices.is_some()) {
                    return Ok((asr.clone(), if with_voices { s.voices.clone() } else { None }));
                }
            }
            if let Some(e) = &s.error {
                bail!("{e}");
            }
            if give_up() {
                bail!("abandonné");
            }
            s = self.changed.wait_timeout(s, Duration::from_millis(250)).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    /// Charge le modèle précis. Les fichiers peuvent être effacés dès le retour.
    pub fn load_precise(&self, dir: &Path) -> Result<()> {
        if self.slot().precise.is_none() {
            let model = Arc::new(precise::load(dir, 4)?);
            self.slot().precise = Some(model);
        }
        Ok(())
    }

    pub fn precise(&self) -> Option<Arc<OfflineRecognizer>> {
        self.slot().precise.clone()
    }

    pub fn release(&self) {
        *self.slot() = Slot::default();
    }
}
