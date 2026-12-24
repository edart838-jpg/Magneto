//! Du micro à la bibliothèque. Les essais avec IA ont besoin de
//! `MAGNETO_MODELS=<dossier>` et `MAGNETO_WAV=<son français 48 kHz>` ; sans eux, ils sont sautés.

use magneto_core::audio::{read_wav, AudioWriter, Format};
use magneto_engine::{api::call, Engine, Options};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

fn options(id: &str, format: &str, transcribe: bool) -> Options {
    Options {
        id: id.into(), title: "Essai".into(), created_ms: 1, language: "fr".into(), format: format.into(),
        rate: 48000, transcribe, diarize: transcribe,
    }
}
fn tone(ms: usize) -> Vec<i16> {
    (0..ms * 48).map(|i| ((i as f32 * 0.05).sin() * 9000.0) as i16).collect()
}
fn ai() -> Option<(PathBuf, Vec<i16>)> {
    let models = std::env::var_os("MAGNETO_MODELS")?;
    let (rate, pcm) = read_wav(Path::new(&std::env::var_os("MAGNETO_WAV")?)).unwrap();
    assert_eq!(rate, 48000);
    Some((models.into(), pcm))
}
fn wait_done(e: &Engine) {
    let t = Instant::now();
    while e.snapshot(0).state != "done" || !e.progress().is_empty() {
        assert!(t.elapsed() < Duration::from_secs(120), "trop long");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn pause_really_skips_sound_and_marks_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let e = Engine::open(dir.path()).unwrap();
    e.start(&options("a", "wav", false)).unwrap();
    assert!(e.start(&options("b", "wav", false)).is_err(), "deux enregistrements à la fois");
    e.push_pcm(&tone(1000)).unwrap();
    e.pause().unwrap();
    e.push_pcm(&tone(5000)).unwrap();
    e.resume().unwrap();
    e.mark().unwrap();
    e.mark().unwrap(); // double appui : un seul repère
    e.push_pcm(&tone(500)).unwrap();
    e.stop().unwrap();
    e.stop().unwrap();
    e.push_pcm(&tone(500)).unwrap();
    let d = e.store().detail("a").unwrap();
    assert_eq!((d.recording.duration_ms, d.recording.status.as_str(), d.marks), (1500, "ready", vec![1000]));
    assert_eq!(read_wav(&e.store().path("a.wav")).unwrap().1.len(), 72000);
    assert_eq!(e.snapshot(0).state, "done");
    e.start(&options("b", "wav", false)).unwrap();
}

#[test]
fn missing_model_never_costs_the_sound() {
    let dir = tempfile::tempdir().unwrap();
    let e = Engine::open(dir.path()).unwrap();
    e.start(&options("a", "wav", true)).unwrap();
    e.push_pcm(&tone(700)).unwrap();
    assert!(e.models().load(&dir.path().join("vide"), "fr", true).is_err());
    std::thread::sleep(Duration::from_millis(400));
    e.push_pcm(&tone(300)).unwrap();
    e.stop().unwrap();
    wait_done(&e);
    assert!(e.snapshot(0).error.unwrap().contains("modèle absent"));
    assert_eq!(e.store().recording("a").unwrap().duration_ms, 1000);
    assert!(e.store().sidecar("a").exists(), "un nouvel essai doit rester possible");
    assert_eq!(e.recover().unwrap().len(), 1);
}

#[test]
fn a_killed_app_loses_nothing() {
    let dir = tempfile::tempdir().unwrap();
    {
        let e = Engine::open(dir.path()).unwrap();
        e.start(&options("a", "wav", false)).unwrap();
        e.push_pcm(&tone(2300)).unwrap();
        e.mark().unwrap();
        std::mem::forget(e); // l'app est tuée : ni stop, ni fermeture
    }
    let e = Engine::open(dir.path()).unwrap();
    assert!(e.recover().unwrap().is_empty());
    let d = e.store().detail("a").unwrap();
    assert_eq!((d.recording.duration_ms, d.recording.status.as_str()), (2300, "ready"));
    assert_eq!((d.marks, d.peaks.len()), (vec![2300], 23));
}

#[test]
fn ffmpeg_reads_our_m4a_even_after_a_crash() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("in.wav");
    let mut w = AudioWriter::create(&wav, Format::Wav, 48000).unwrap();
    w.pcm(&tone(5000)).unwrap();
    w.finish().unwrap();
    let adts = dir.path().join("in.aac");
    let made = Command::new("ffmpeg").args(["-v", "error", "-i"]).arg(&wav).args(["-c:a", "aac", "-b:a", "96k"]).arg(&adts).status();
    if !made.is_ok_and(|s| s.success()) {
        eprintln!("ffmpeg absent : essai sauté");
        return;
    }
    let data = std::fs::read(&adts).unwrap();
    for crash in [false, true] {
        let home = dir.path().join(format!("app{crash}"));
        let mut e = Engine::open(&home).unwrap();
        e.start(&options("a", "m4a", false)).unwrap();
        e.push_pcm(&tone(5000)).unwrap();
        let mut at = 0;
        while at < data.len() {
            let len = (usize::from(data[at + 3] & 3) << 11) | (usize::from(data[at + 4]) << 3) | usize::from(data[at + 5] >> 5);
            e.push_aac(&data[at + 7..at + len]).unwrap();
            at += len;
        }
        if crash {
            std::mem::forget(e);
            e = Engine::open(&home).unwrap();
            e.recover().unwrap();
        } else {
            e.stop().unwrap();
        }
        let r = e.store().recording("a").unwrap();
        assert_eq!(r.file, "a.m4a");
        let path = e.store().path("a.m4a");
        assert!(!e.store().path("a.aac").exists());
        let probe = Command::new("ffprobe")
            .args(["-v", "error", "-show_entries", "stream=codec_name,sample_rate,channels:format=duration", "-of", "csv=p=0"])
            .arg(&path).output().unwrap();
        let info = String::from_utf8(probe.stdout).unwrap();
        assert!(info.starts_with("aac,48000,1"), "{info}");
        assert!((info.lines().last().unwrap().parse::<f32>().unwrap() - 5.0).abs() < 0.1, "{info}");
        // Décodage complet, puis à partir du milieu : aucune erreur.
        for seek in ["0", "2.5"] {
            let out = Command::new("ffmpeg").args(["-v", "error", "-ss", seek, "-i"]).arg(&path).args(["-f", "null", "-"]).output().unwrap();
            assert!(out.status.success() && out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
        }
    }
}

#[test]
fn live_text_then_precise_voices() {
    let Some((models, pcm)) = ai() else { return };
    let dir = tempfile::tempdir().unwrap();
    let e = Engine::open(dir.path()).unwrap();
    // On parle avant que les modèles soient prêts : rien ne doit manquer.
    e.start(&options("a", "wav", true)).unwrap();
    let (before, after) = pcm.split_at(pcm.len() / 3);
    before.chunks(960).for_each(|c| e.push_pcm(c).unwrap());
    assert!(!e.snapshot(0).model_ready);
    e.models().load(&models, "fr", true).unwrap();
    after.chunks(960).for_each(|c| e.push_pcm(c).unwrap());
    let t = Instant::now();
    while e.snapshot(0).partial.is_empty() && e.snapshot(0).lines.is_empty() {
        assert!(t.elapsed() < Duration::from_secs(20), "pas de texte en direct");
        std::thread::sleep(Duration::from_millis(5));
    }
    e.stop().unwrap();
    wait_done(&e);
    let d = e.store().detail("a").unwrap();
    assert_eq!(d.recording.status, "ready");
    let text = d.turns.iter().map(|t| t.text.to_lowercase()).collect::<Vec<_>>().join(" ");
    assert!(text.contains("bonjour à tous") && text.contains("semaine prochaine"), "{text}");
    assert_eq!(d.speakers.len(), 3);
    assert!(!e.store().sidecar("a").exists(), "la copie de travail doit être effacée");
    assert!(e.release_models());
    assert_eq!(e.store().list("batterie", false).unwrap().len(), 1);
}

#[test]
fn text_resumes_after_a_crash() {
    let Some((models, pcm)) = ai() else { return };
    let dir = tempfile::tempdir().unwrap();
    {
        let e = Engine::open(dir.path()).unwrap();
        e.start(&options("a", "wav", true)).unwrap();
        e.push_pcm(&pcm).unwrap();
        std::mem::forget(e);
    }
    let e = Engine::open(dir.path()).unwrap();
    let todo = e.recover().unwrap();
    assert_eq!((todo.len(), todo[0].language.as_str()), (1, "fr"));
    e.models().load(&models, "fr", true).unwrap();
    e.process("a").unwrap();
    let t = Instant::now();
    while !e.progress().is_empty() {
        assert!(t.elapsed() < Duration::from_secs(120));
        std::thread::sleep(Duration::from_millis(20));
    }
    let d = e.store().detail("a").unwrap();
    assert_eq!((d.recording.status.as_str(), d.speakers.len()), ("ready", 3));
    assert!((d.recording.duration_ms - pcm.len() as i64 / 48).abs() <= 1);
}

#[test]
fn commands_travel_as_json() {
    let dir = tempfile::tempdir().unwrap();
    let e = Engine::open(dir.path()).unwrap();
    call(&e, r#"{"do":"start","id":"a","title":"Note","created_ms":5,"language":"en","format":"wav","rate":48000,"transcribe":false,"diarize":false}"#).unwrap();
    e.push_pcm(&tone(200)).unwrap();
    assert!(call(&e, r#"{"do":"snapshot","from":0}"#).unwrap().contains(r#""state":"recording""#));
    assert_eq!(call(&e, r#"{"do":"stop"}"#).unwrap(), r#""a""#);
    assert!(call(&e, r#"{"do":"list","query":"note","trash":false}"#).unwrap().contains(r#""duration_ms":200"#));
    assert_eq!(call(&e, r#"{"do":"analyzers"}"#).unwrap(), "[]");
    assert!(call(&e, r#"{"do":"purge","id":"a"}"#).is_err());
    assert!(call(&e, r#"{"do":"rename","id":"a","title":"  "}"#).is_err());
    assert!(call(&e, r#"{"do":"inconnu"}"#).is_err());
    assert!(call(&e, r#"{"do":"start","id":"../x","title":"","created_ms":0,"language":"fr","format":"wav","rate":48000,"transcribe":false,"diarize":false}"#).is_err());
    let out = dir.path().join("x.txt");
    call(&e, &format!(r#"{{"do":"export","id":"a","format":"txt","path":{:?}}}"#, out.to_str().unwrap())).unwrap();
    assert!(std::fs::read_to_string(out).unwrap().starts_with("Note"));
}

/// `MAGNETO_PRECIS=<dossier Parakeet>` en plus des deux autres variables.
#[test]
fn second_pass_replaces_the_text_and_keeps_the_voices() {
    let (Some((models, pcm)), Some(precise)) = (ai(), std::env::var_os("MAGNETO_PRECIS")) else { return };
    let dir = tempfile::tempdir().unwrap();
    {
        let e = Engine::open(dir.path()).unwrap();
        e.set_two_passes(true);
        e.models().load(&models, "fr", true).unwrap();
        e.start(&options("a", "wav", true)).unwrap();
        e.push_pcm(&pcm).unwrap();
        e.stop().unwrap();
        wait_done(&e);
        assert_eq!(e.store().recording("a").unwrap().status, "refine");
        assert!(e.store().sidecar("a").exists());
        e.store().rename_speaker("a", 1, "Karim").unwrap();
    }
    // L'app est fermée entre les deux passes : rien n'est oublié.
    let e = Engine::open(dir.path()).unwrap();
    let todo = e.recover().unwrap();
    assert_eq!((todo.len(), todo[0].refine), (1, true));
    assert!(e.refine("a").is_err(), "modèle précis pas encore chargé");
    e.models().load_precise(Path::new(&precise)).unwrap();
    // Une dictée en cours, même en pause, passe avant la relecture.
    e.start(&options("b", "wav", false)).unwrap();
    e.pause().unwrap();
    e.refine("a").unwrap();
    std::thread::sleep(Duration::from_secs(8));
    assert_eq!(e.store().recording("a").unwrap().status, "refine");
    e.stop().unwrap();
    wait_done_jobs(&e);
    let d = e.store().detail("a").unwrap();
    assert_eq!((d.recording.status.as_str(), d.speakers.len()), ("ready", 3));
    assert_eq!(d.speakers[1], "Karim");
    let text = d.turns.iter().map(|t| t.text.to_lowercase()).collect::<Vec<_>>().join(" ");
    assert!(text.contains("bonjour à tous") && text.contains("semaine prochaine"), "{text}");
    assert!(!e.store().sidecar("a").exists());
    assert!(e.recover().unwrap().is_empty());
}

fn wait_done_jobs(e: &Engine) {
    let t = Instant::now();
    while !e.progress().is_empty() {
        assert!(t.elapsed() < Duration::from_secs(300), "trop long");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_pending_second_pass_survives_without_the_model() {
    let dir = tempfile::tempdir().unwrap();
    let e = Engine::open(dir.path()).unwrap();
    e.start(&options("a", "wav", false)).unwrap();
    e.push_pcm(&tone(200)).unwrap();
    e.stop().unwrap();
    std::fs::write(e.store().sidecar("a"), [0u8; 6400]).unwrap();
    call(&e, r#"{"do":"two_passes","on":true}"#).unwrap();
    e.store().set_status("a", "refine").unwrap();
    assert!(call(&e, r#"{"do":"recover"}"#).unwrap().contains(r#""refine":true"#));
    assert!(call(&e, r#"{"do":"refine","id":"a"}"#).is_err());
    assert!(call(&e, r#"{"do":"load_precise","dir":"/absent"}"#).is_err());
    assert_eq!(e.store().recording("a").unwrap().status, "refine");
}
