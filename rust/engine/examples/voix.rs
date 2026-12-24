//! Affiche la ressemblance entre les voix trouvées : sert à régler les seuils.
use magneto_core::audio::{read_wav, Decimator};
use magneto_engine::voices::{similarity, Voices};
use std::path::Path;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let (rate, pcm) = read_wav(Path::new(&args[1]))?;
    let mut out = Vec::new();
    Decimator::new(rate)?.process(&pcm, &mut out);
    let sound: Vec<f32> = out.iter().map(|&s| f32::from(s) / 32768.0).collect();
    let v = Voices::load(&Path::new(&args[2]).join("voices"), 2)?;
    let spans = v.spans(sound.len(), |a, n| Ok(sound[a..a + n].to_vec()), |_| {})?;
    let count = spans.iter().map(|s| s.speaker + 1).max().unwrap_or(0);
    let mut prints = Vec::new();
    for id in 0..count {
        let (mut audio, mut ms) = (Vec::new(), 0);
        for s in spans.iter().filter(|s| s.speaker == id) {
            ms += s.end_ms - s.start_ms;
            let (a, b) = (s.start_ms as usize * 16, (s.end_ms as usize * 16).min(sound.len()));
            if audio.len() < 320_000 { audio.extend_from_slice(&sound[a..b]); }
        }
        println!("voix {id} : {:.1} s", ms as f32 / 1000.0);
        prints.push(v.embed(&audio));
    }
    for (i, a) in prints.iter().enumerate() {
        let row: Vec<String> = prints.iter().map(|b| match (a, b) {
            (Some(a), Some(b)) => format!("{:.2}", similarity(a, b)),
            _ => "  - ".into(),
        }).collect();
        println!("{i} | {}", row.join("  "));
    }
    Ok(())
}
