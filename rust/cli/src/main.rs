//! magneto transcrire <fichier.wav> <modèles> [fr|en] [txt|srt|json]
//! magneto deballer <Kroko….data> <dossier>

use anyhow::{bail, Context, Result};
use magneto_core::{audio::read_wav, export};
use magneto_engine::{kroko, Engine, Options};
use std::path::Path;
use std::time::{Duration, Instant};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["transcrire", wav, models, rest @ ..] => transcribe(
            Path::new(wav),
            Path::new(models),
            rest.first().copied().unwrap_or("fr"),
            rest.get(1).copied().unwrap_or("txt"),
        ),
        ["deballer", data, out] => {
            let header = kroko::unpack(&std::fs::read(data)?, Path::new(out))?;
            println!("{header}");
            Ok(())
        }
        _ => bail!("usage :\n  magneto transcrire <fichier.wav> <modèles> [fr|en] [txt|srt|json]\n  magneto deballer <modele.data> <dossier>"),
    }
}

/// Le moteur attend le 48 kHz du micro ; les fichiers d'essai ont parfois une autre cadence.
fn to_48k((rate, pcm): (u32, Vec<i16>)) -> (u32, Vec<i16>) {
    if rate.is_multiple_of(16_000) || pcm.len() < 2 {
        return (rate, pcm);
    }
    let step = f64::from(rate) / 48_000.0;
    let len = (pcm.len() as f64 / step) as usize;
    let at = |i: usize| f64::from(pcm[i.min(pcm.len() - 1)]);
    let out = (0..len).map(|i| {
        let x = i as f64 * step;
        let (n, f) = (x as usize, x.fract());
        (at(n) * (1.0 - f) + at(n + 1) * f) as i16
    });
    (48_000, out.collect())
}

/// Passe par le même chemin que l'app : micro simulé, copie 16 kHz, base, export.
fn transcribe(wav: &Path, models: &Path, language: &str, format: &str) -> Result<()> {
    let (rate, pcm) = to_48k(read_wav(wav)?);
    let dir = std::env::temp_dir().join(format!("magneto-{}", std::process::id()));
    let engine = Engine::open(&dir)?;
    let t0 = Instant::now();
    engine.models().load(models, language, true)?;
    // MAGNETO_PRECIS=<dossier du modèle Parakeet> ajoute la seconde passe.
    let precise = std::env::var_os("MAGNETO_PRECIS");
    engine.set_two_passes(precise.is_some());
    let loaded = t0.elapsed();
    engine.start(&Options {
        id: "essai".into(),
        title: wav.file_stem().context("nom de fichier")?.to_string_lossy().into(),
        created_ms: 0, language: language.into(), format: "wav".into(), rate, transcribe: true, diarize: true,
    })?;
    let t1 = Instant::now();
    pcm.chunks(960).try_for_each(|c| engine.push_pcm(c))?;
    let id = engine.stop()?;
    let mut text_done = None;
    while engine.snapshot(0).state != "done" {
        if text_done.is_none() && engine.progress().iter().any(|p| p.stage == "voices") {
            text_done = Some(t1.elapsed());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let all = t1.elapsed();
    if let Some(e) = engine.snapshot(0).error {
        bail!(e);
    }
    let seconds = pcm.len() as f32 / rate as f32;
    if let Some(dir) = precise {
        // Comme l'app : on rend la mémoire du direct avant de charger le gros modèle.
        while !engine.release_models() {
            std::thread::sleep(Duration::from_millis(5));
        }
        let t2 = Instant::now();
        engine.models().load_precise(Path::new(&dir))?;
        let load = t2.elapsed().as_secs_f32();
        engine.refine(&id)?;
        while !engine.progress().is_empty() {
            std::thread::sleep(Duration::from_millis(5));
        }
        let pass = t2.elapsed().as_secs_f32() - load;
        anyhow::ensure!(engine.store().recording(&id)?.status == "ready", "la seconde passe a échoué");
        eprintln!("seconde passe : chargement {load:.2} s · texte {pass:.2} s ({:.3}x)", pass / seconds);
    }
    println!("{}", export::render(&engine.store().detail(&id)?, format)?);
    let text = text_done.unwrap_or(all);
    eprintln!(
        "{seconds:.1} s de son · chargement {:.2} s · texte {:.2} s ({:.3}x) · voix {:.2} s ({:.3}x) · mémoire max {} Mo",
        loaded.as_secs_f32(), text.as_secs_f32(), text.as_secs_f32() / seconds,
        (all - text).as_secs_f32(), (all - text).as_secs_f32() / seconds, peak_memory(),
    );
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

fn peak_memory() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status.lines().find_map(|l| l.strip_prefix("VmHWM:")?.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0) / 1024
}
