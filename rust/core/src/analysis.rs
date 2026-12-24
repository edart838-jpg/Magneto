//! Emplacement pour un futur analyseur sémantique local (résumé, actions…).
//!
//! Aucun analyseur n'est livré : l'app n'affiche rien tant que [`Registry`] est vide.
//! Pour en ajouter un, il suffit d'écrire [`Analyzer`] et de l'enregistrer dans
//! `magneto-engine`. Le découpage des longs textes, l'annulation, les liens vers
//! l'audio et l'enregistrement dans la base sont déjà faits ici. Un analyseur ne
//! reçoit que du texte : ni fichier, ni réseau.

use crate::store::Detail;
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Une réplique, telle que l'analyseur la voit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub index: usize,
    pub speaker: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Point {
    pub text: String,
    /// Répliques d'où vient l'information : l'app peut y ramener l'audio.
    #[serde(default)]
    pub sources: Vec<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Analysis {
    #[serde(default)]
    pub analyzer: String,
    pub summary: String,
    #[serde(default)]
    pub points: Vec<Point>,
    #[serde(default)]
    pub actions: Vec<Point>,
}

pub trait Analyzer: Send + Sync {
    /// Identifiant stable, version comprise (« mon-modele-1 »).
    fn id(&self) -> &str;
    /// Nom montré à l'utilisateur.
    fn name(&self) -> &str;
    /// Longueur de texte acceptée en une fois, en caractères.
    fn max_chars(&self) -> usize;
    /// Analyse une partie de la conversation.
    fn analyze(&self, language: &str, lines: &[Line]) -> Result<Analysis>;
    /// Réunit les analyses de plusieurs parties.
    fn merge(&self, language: &str, parts: Vec<Analysis>) -> Result<Analysis>;
}

#[derive(Default, Clone)]
pub struct Registry(Vec<Arc<dyn Analyzer>>);

impl Registry {
    pub fn register(&mut self, analyzer: Arc<dyn Analyzer>) {
        self.0.retain(|a| a.id() != analyzer.id());
        self.0.push(analyzer);
    }
    pub fn get(&self, id: &str) -> Option<&Arc<dyn Analyzer>> {
        self.0.iter().find(|a| a.id() == id)
    }
    /// Couples (identifiant, nom).
    pub fn list(&self) -> Vec<(String, String)> {
        self.0.iter().map(|a| (a.id().to_owned(), a.name().to_owned())).collect()
    }
}

/// Regroupe les répliques sans dépasser `max` ; une réplique trop longue est coupée entre deux mots.
fn split(lines: Vec<Line>, max: usize) -> Vec<Vec<Line>> {
    let mut parts: Vec<Vec<Line>> = Vec::new();
    let mut used = usize::MAX;
    let mut add = |line: Line| {
        let len = line.text.chars().count() + line.speaker.chars().count() + 4;
        if used.saturating_add(len) > max {
            parts.push(Vec::new());
            used = 0;
        }
        used += len;
        if let Some(last) = parts.last_mut() {
            last.push(line);
        }
    };
    for line in lines {
        let room = max.saturating_sub(line.speaker.chars().count() + 4).max(1);
        let mut piece = String::new();
        for word in line.text.split(' ') {
            if !piece.is_empty() && piece.chars().count() + 1 + word.chars().count() > room {
                add(Line { text: std::mem::take(&mut piece), ..line.clone() });
            }
            if !piece.is_empty() {
                piece.push(' ');
            }
            piece.push_str(word);
        }
        add(Line { text: piece, ..line });
    }
    parts
}

pub fn run(analyzer: &dyn Analyzer, d: &Detail, cancel: &AtomicBool, mut progress: impl FnMut(f32)) -> Result<Analysis> {
    let lines: Vec<Line> = d
        .turns
        .iter()
        .enumerate()
        .map(|(index, t)| Line { index, speaker: d.speakers[t.turn.speaker as usize].clone(), text: t.text.clone() })
        .collect();
    if lines.is_empty() {
        bail!("il n'y a pas de texte à analyser");
    }
    let language = &d.recording.language;
    let parts = split(lines, analyzer.max_chars());
    let mut results = Vec::with_capacity(parts.len());
    for (i, part) in parts.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            bail!("analyse annulée");
        }
        results.push(analyzer.analyze(language, part)?);
        progress((i + 1) as f32 / parts.len() as f32);
    }
    let mut out = match results.len() {
        1 => results.remove(0),
        _ => analyzer.merge(language, results)?,
    };
    out.analyzer = analyzer.id().to_owned();
    // Un modèle peut inventer une référence : on ne garde que les répliques qui existent.
    for p in out.points.iter_mut().chain(&mut out.actions) {
        p.sources.retain(|&s| s < d.turns.len());
        p.sources.sort_unstable();
        p.sources.dedup();
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    struct Fake;
    impl Analyzer for Fake {
        fn id(&self) -> &str { "essai-1" }
        fn name(&self) -> &str { "Essai" }
        fn max_chars(&self) -> usize { 60 }
        fn analyze(&self, _: &str, lines: &[Line]) -> Result<Analysis> {
            Ok(Analysis {
                summary: format!("{} répliques", lines.len()),
                points: vec![Point { text: lines[0].text.clone(), sources: vec![lines[0].index, 9999, lines[0].index] }],
                ..Default::default()
            })
        }
        fn merge(&self, _: &str, parts: Vec<Analysis>) -> Result<Analysis> {
            Ok(Analysis {
                summary: format!("{} parties", parts.len()),
                points: parts.into_iter().flat_map(|p| p.points).collect(),
                ..Default::default()
            })
        }
    }

    fn detail(dir: &std::path::Path, n: usize) -> (crate::store::Store, Detail) {
        use crate::fusion::{Turn, Word};
        let s = crate::store::Store::open(dir).unwrap();
        s.create(&crate::store::Recording {
            id: "a".into(), title: "t".into(), created_ms: 0, duration_ms: 0, file: "a.wav".into(), format: "wav".into(),
            language: "fr".into(), transcribe: true, diarize: true, status: String::new(), size: 0, deleted_ms: None,
            voices: 0, preview: String::new(),
        }).unwrap();
        let turns: Vec<Turn> = (0..n as u64).map(|i| Turn {
            speaker: (i % 2) as u32, start_ms: i * 1000, end_ms: i * 1000 + 900,
            words: vec![Word { text: format!("Réplique numéro {i}"), start_ms: i * 1000, end_ms: i * 1000 + 900 }],
        }).collect();
        s.replace_turns("a", &turns).unwrap();
        let d = s.detail("a").unwrap();
        (s, d)
    }

    #[test]
    fn a_plugged_analyzer_runs_is_checked_and_saved() {
        let dir = tempfile::tempdir().unwrap();
        let (store, d) = detail(dir.path(), 10);
        let mut reg = Registry::default();
        assert!(reg.list().is_empty());
        reg.register(Arc::new(Fake));
        let mut seen = vec![];
        let a = run(reg.get("essai-1").unwrap().as_ref(), &d, &AtomicBool::new(false), |p| seen.push(p)).unwrap();
        assert!(a.points.iter().all(|p| p.sources.len() == 1 && p.sources[0] < 10));
        assert_eq!(seen.last(), Some(&1.0));
        store.save_analysis("a", 1, &a).unwrap();
        assert_eq!(store.detail("a").unwrap().analyses, [a]);
    }

    #[test]
    fn it_can_be_cancelled_and_refuses_empty_text() {
        let dir = tempfile::tempdir().unwrap();
        let (_s, mut d) = detail(dir.path(), 3);
        assert!(run(&Fake, &d, &AtomicBool::new(true), |_| {}).is_err());
        d.turns.clear();
        assert!(run(&Fake, &d, &AtomicBool::new(false), |_| {}).is_err());
    }

    proptest! {
        #[test]
        fn splitting_keeps_every_word_in_order(texts in prop::collection::vec("[a-zé]{1,12}( [a-zé]{1,12}){0,30}", 1..30), max in 30usize..200) {
            let lines: Vec<Line> = texts.iter().enumerate()
                .map(|(index, t)| Line { index, speaker: "V".into(), text: t.clone() }).collect();
            let parts = split(lines, max);
            let back: Vec<String> = parts.iter().flatten().map(|l| l.text.clone()).collect();
            prop_assert_eq!(back.join(" "), texts.join(" "));
            for p in &parts {
                prop_assert!(!p.is_empty());
                prop_assert!(p.iter().map(|l| l.text.chars().count() + 5).sum::<usize>() <= max);
            }
        }
    }
}
