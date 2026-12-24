//! Commandes de l'app, en JSON. Seul le son passe par un chemin à part.

use crate::{Engine, Options};
use anyhow::Result;
use magneto_core::export;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
enum Call {
    Start(Options),
    Pause,
    Resume,
    Mark,
    Stop,
    Snapshot { from: usize },
    Progress,
    LoadModels { dir: PathBuf, language: String, voices: bool },
    ModelsReady { language: String, voices: bool },
    LoadPrecise { dir: PathBuf },
    PreciseReady,
    TwoPasses { on: bool },
    Refine { id: String },
    ReleaseModels,
    Recover,
    Process { id: String },
    List { query: String, trash: bool },
    Detail { id: String },
    AudioPath { id: String },
    Rename { id: String, title: String },
    RenameVoice { id: String, voice: u32, name: String },
    Trash { id: String, now: i64 },
    Restore { id: String },
    Purge { id: String },
    PurgeOld { now: i64 },
    Export { id: String, format: String, path: PathBuf },
    Analyzers,
    Analyze { id: String, analyzer: String, now: i64 },
    CancelAnalysis,
}

pub fn call(e: &Engine, request: &str) -> Result<String> {
    let s = e.store();
    let done = Ok::<_, anyhow::Error>(Value::Null);
    let value: Value = match serde_json::from_str(request)? {
        Call::Start(options) => e.start(&options).and(done),
        Call::Pause => e.pause().and(done),
        Call::Resume => e.resume().and(done),
        Call::Mark => e.mark().and(done),
        Call::Stop => Ok(json!(e.stop()?)),
        Call::Snapshot { from } => Ok(serde_json::to_value(e.snapshot(from))?),
        Call::Progress => Ok(serde_json::to_value(e.progress())?),
        Call::LoadModels { dir, language, voices } => e.models().load(&dir, &language, voices).and(done),
        Call::ModelsReady { language, voices } => Ok(json!(e.models().has(&language, voices))),
        Call::LoadPrecise { dir } => e.load_precise(&dir).and(done),
        Call::PreciseReady => Ok(json!(e.models().precise().is_some())),
        Call::TwoPasses { on } => {
            e.set_two_passes(on);
            done
        }
        Call::Refine { id } => e.refine(&id).and(done),
        Call::ReleaseModels => Ok(json!(e.release_models())),
        Call::Recover => Ok(serde_json::to_value(e.recover()?)?),
        Call::Process { id } => e.process(&id).and(done),
        Call::List { query, trash } => Ok(serde_json::to_value(s.list(&query, trash)?)?),
        Call::Detail { id } => Ok(serde_json::to_value(s.detail(&id)?)?),
        Call::AudioPath { id } => Ok(json!(s.path(&s.recording(&id)?.file))),
        Call::Rename { id, title } => s.rename(&id, &title).and(done),
        Call::RenameVoice { id, voice, name } => s.rename_speaker(&id, voice, &name).and(done),
        Call::Trash { id, now } => s.trash(&id, now).and(done),
        Call::Restore { id } => s.restore(&id).and(done),
        Call::Purge { id } => s.purge(&id).and(done),
        Call::PurgeOld { now } => Ok(json!(s.purge_old(now)?)),
        Call::Export { id, format, path } => {
            std::fs::write(path, export::render(&s.detail(&id)?, &format)?)?;
            done
        }
        Call::Analyzers => Ok(json!(e.analyzers().iter().map(|(id, name)| json!({"id": id, "name": name})).collect::<Vec<_>>())),
        Call::Analyze { id, analyzer, now } => Ok(serde_json::to_value(e.analyze(&id, &analyzer, now)?)?),
        Call::CancelAnalysis => {
            e.cancel_analysis();
            done
        }
    }?;
    Ok(value.to_string())
}
