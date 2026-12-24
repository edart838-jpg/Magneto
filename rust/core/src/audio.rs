//! Écriture du son, rééchantillonnage et forme d'onde.
//!
//! Les fichiers restent lisibles même si l'app est tuée : l'ADTS n'a pas
//! d'index final, et l'en-tête WAV est remis à jour chaque seconde.

use anyhow::{bail, Context, Result};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

/// Passe de 48 kHz (ou 16 kHz) à 16 kHz, avec filtre anti-repliement.
pub struct Decimator {
    factor: usize,
    taps: Vec<f32>,
    history: Vec<f32>,
    phase: usize,
}

impl Decimator {
    pub fn new(input_rate: u32) -> Result<Self> {
        if input_rate == 0 || !input_rate.is_multiple_of(crate::MODEL_RATE) {
            bail!("cadence {input_rate} Hz non prise en charge");
        }
        let factor = (input_rate / crate::MODEL_RATE) as usize;
        let taps = if factor == 1 { vec![1.0] } else { low_pass(32 * factor + 1, 0.45 / factor as f32) };
        Ok(Self { factor, history: vec![0.0; taps.len()], taps, phase: 1 })
    }

    pub fn process(&mut self, input: &[i16], out: &mut Vec<i16>) {
        if self.factor == 1 {
            out.extend_from_slice(input);
            return;
        }
        let n = self.taps.len();
        self.history.extend(input.iter().map(|&s| f32::from(s)));
        let mut end = n + self.phase;
        while end < self.history.len() + 1 {
            let window = &self.history[end - n..end];
            let y: f32 = window.iter().zip(&self.taps).map(|(a, b)| a * b).sum();
            out.push(y.round().clamp(-32768.0, 32767.0) as i16);
            end += self.factor;
        }
        // On garde n échantillons d'avance et la phase restante.
        let keep_from = self.history.len() - n;
        self.phase = end - self.history.len();
        self.history.drain(..keep_from);
    }
}

fn low_pass(len: usize, cutoff: f32) -> Vec<f32> {
    use std::f32::consts::PI;
    let mid = (len - 1) as f32 / 2.0;
    let mut taps: Vec<f32> = (0..len)
        .map(|i| {
            let x = i as f32 - mid;
            let sinc = if x == 0.0 { 2.0 * cutoff } else { (2.0 * PI * cutoff * x).sin() / (PI * x) };
            let w = 2.0 * PI * i as f32 / (len - 1) as f32;
            sinc * (0.42 - 0.5 * w.cos() + 0.08 * (2.0 * w).cos())
        })
        .collect();
    let sum: f32 = taps.iter().sum();
    taps.iter_mut().for_each(|t| *t /= sum);
    taps
}

/// Crêtes de la forme d'onde, dix par seconde, sur un octet.
pub struct PeakMeter {
    per_peak: usize,
    seen: usize,
    current: u16,
    pub peaks: Vec<u8>,
}

impl PeakMeter {
    pub fn new(rate: u32) -> Self {
        Self { per_peak: (rate / 10) as usize, seen: 0, current: 0, peaks: Vec::new() }
    }

    pub fn push(&mut self, pcm: &[i16]) {
        for &s in pcm {
            self.current = self.current.max(s.unsigned_abs());
            self.seen += 1;
            if self.seen == self.per_peak {
                // Racine carrée : les voix faibles restent visibles.
                let v = (f32::from(self.current) / 32768.0).sqrt() * 255.0;
                self.peaks.push(v.min(255.0) as u8);
                self.seen = 0;
                self.current = 0;
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// AAC dans un fichier M4A (ADTS pendant l'enregistrement).
    M4a,
    Wav,
}

impl Format {
    pub fn parse(s: &str) -> Result<Self> {
        match s {
            "m4a" => Ok(Self::M4a),
            "wav" => Ok(Self::Wav),
            other => bail!("format inconnu : {other}"),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::M4a => "m4a",
            Self::Wav => "wav",
        }
    }
    /// Extension du fichier pendant l'enregistrement.
    pub fn live_extension(self) -> &'static str {
        match self {
            Self::M4a => "aac",
            Self::Wav => "wav",
        }
    }
}

pub const RATES: [u32; 13] =
    [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350];

/// En-tête ADTS d'une trame AAC-LC mono.
pub fn adts_header(payload: usize, rate: u32) -> Result<[u8; 7]> {
    let index = RATES.iter().position(|&r| r == rate).context("cadence AAC inconnue")? as u8;
    let len = payload + 7;
    if len >= 1 << 13 {
        bail!("trame AAC trop longue : {payload} octets");
    }
    let channels = 1u8;
    Ok([
        0xFF,
        0xF1,
        (1 << 6) | (index << 2) | (channels >> 2),
        ((channels & 3) << 6) | (len >> 11) as u8,
        (len >> 3) as u8,
        (((len & 7) << 5) as u8) | 0x1F,
        0xFC,
    ])
}

pub enum AudioWriter {
    Adts { file: File, rate: u32 },
    Wav { file: File, rate: u32, bytes: u64, since_header: u64 },
}

impl AudioWriter {
    pub fn create(path: &Path, format: Format, rate: u32) -> Result<Self> {
        let mut file = OpenOptions::new().create_new(true).write(true).read(true).open(path)
            .with_context(|| format!("création de {}", path.display()))?;
        Ok(match format {
            Format::M4a => Self::Adts { file, rate },
            Format::Wav => {
                file.write_all(&wav_header(rate, 0))?;
                Self::Wav { file, rate, bytes: 0, since_header: 0 }
            }
        })
    }

    /// Son brut. Sans effet en M4A, où ce sont les trames AAC qui comptent.
    pub fn pcm(&mut self, pcm: &[i16]) -> Result<()> {
        if let Self::Wav { file, rate, bytes, since_header } = self {
            file.write_all(&pcm_bytes(pcm))?;
            *bytes += pcm.len() as u64 * 2;
            *since_header += pcm.len() as u64;
            if *since_header >= u64::from(*rate) {
                *since_header = 0;
                patch_wav(file, *rate, *bytes)?;
            }
        }
        Ok(())
    }

    /// Une trame AAC sortie de l'encodeur Android. Sans effet en WAV.
    pub fn aac(&mut self, frame: &[u8]) -> Result<()> {
        if let Self::Adts { file, rate } = self {
            if !frame.is_empty() {
                let mut unit = adts_header(frame.len(), *rate)?.to_vec();
                unit.extend_from_slice(frame);
                file.write_all(&unit)?; // un seul appel : jamais une trame à moitié écrite par nous
            }
        }
        Ok(())
    }

    pub fn finish(&mut self) -> Result<()> {
        match self {
            Self::Adts { file, .. } => file.sync_all()?,
            Self::Wav { file, rate, bytes, .. } => {
                patch_wav(file, *rate, *bytes)?;
                file.sync_all()?;
            }
        }
        Ok(())
    }
}

pub fn pcm_bytes(pcm: &[i16]) -> Vec<u8> {
    pcm.iter().flat_map(|s| s.to_le_bytes()).collect()
}

fn wav_header(rate: u32, data: u64) -> [u8; 44] {
    let data = data.min(u64::from(u32::MAX) - 36) as u32;
    let mut h = [0u8; 44];
    h[..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&(data + 36).to_le_bytes());
    h[8..16].copy_from_slice(b"WAVEfmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes());
    h[22..24].copy_from_slice(&1u16.to_le_bytes());
    h[24..28].copy_from_slice(&rate.to_le_bytes());
    h[28..32].copy_from_slice(&(rate * 2).to_le_bytes());
    h[32..34].copy_from_slice(&2u16.to_le_bytes());
    h[34..36].copy_from_slice(&16u16.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data.to_le_bytes());
    h
}

fn patch_wav(file: &mut File, rate: u32, bytes: u64) -> Result<()> {
    file.seek(SeekFrom::Start(0))?;
    file.write_all(&wav_header(rate, bytes))?;
    file.seek(SeekFrom::End(0))?;
    Ok(())
}

/// Répare l'en-tête d'un WAV interrompu. Rend le nombre d'échantillons.
pub fn repair_wav(path: &Path) -> Result<u64> {
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    let mut head = [0u8; 44];
    file.read_exact(&mut head).context("WAV trop court")?;
    if &head[..4] != b"RIFF" {
        bail!("ce n'est pas un WAV");
    }
    let rate = u32::from_le_bytes([head[24], head[25], head[26], head[27]]);
    let bytes = (file.metadata()?.len() - 44) & !1;
    patch_wav(&mut file, rate, bytes)?;
    Ok(bytes / 2)
}

/// Lit un WAV PCM 16 bits mono (essais sur PC).
pub fn read_wav(path: &Path) -> Result<(u32, Vec<i16>)> {
    let data = std::fs::read(path)?;
    if data.len() < 12 || &data[..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        bail!("{} n'est pas un WAV", path.display());
    }
    let (mut at, mut rate) = (12, 0);
    while at + 8 <= data.len() {
        let size = u32::from_le_bytes(data[at + 4..at + 8].try_into()?) as usize;
        let body = &data[at + 8..(at + 8 + size).min(data.len())];
        match &data[at..at + 4] {
            b"fmt " if body.len() >= 16 => {
                let field = |i: usize| u16::from_le_bytes([body[i], body[i + 1]]);
                if (field(0), field(2), field(14)) != (1, 1, 16) {
                    bail!("seul le WAV mono 16 bits est lu");
                }
                rate = u32::from_le_bytes(body[4..8].try_into()?);
            }
            b"data" => {
                let pcm = body.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
                return Ok((rate, pcm));
            }
            _ => {}
        }
        at += 8 + size + (size & 1);
    }
    bail!("WAV sans données")
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn tone(rate: f32, hz: f32, n: usize) -> Vec<i16> {
        (0..n).map(|i| ((i as f32 * hz * std::f32::consts::TAU / rate).sin() * 16000.0) as i16).collect()
    }
    fn rms(x: &[i16]) -> f32 {
        (x.iter().map(|&s| f32::from(s).powi(2)).sum::<f32>() / x.len() as f32).sqrt()
    }

    #[test]
    fn voice_passes_and_ultrasound_is_removed() {
        for (hz, low, high) in [(440.0, 11000.0, 11600.0), (3000.0, 11000.0, 11600.0), (12000.0, 0.0, 30.0)] {
            let mut out = vec![];
            Decimator::new(48000).unwrap().process(&tone(48000.0, hz, 48000), &mut out);
            let level = rms(&out[200..]);
            assert!((low..=high).contains(&level), "{hz} Hz : {level}");
        }
    }

    proptest! {
        /// Le découpage du micro ne change ni le nombre ni la valeur des échantillons.
        #[test]
        fn chunking_never_changes_the_result(cuts in prop::collection::vec(1usize..2000, 1..40)) {
            let total: usize = cuts.iter().sum();
            let input = tone(48000.0, 700.0, total);
            let (mut whole, mut parts) = (vec![], vec![]);
            Decimator::new(48000).unwrap().process(&input, &mut whole);
            let mut d = Decimator::new(48000).unwrap();
            let mut at = 0;
            for c in cuts { d.process(&input[at..at + c], &mut parts); at += c; }
            prop_assert_eq!(&whole, &parts);
            prop_assert!((whole.len() as i64 - (total / 3) as i64).abs() <= 1);
        }

        /// Chaque échantillon écrit est relu une fois, dans l'ordre.
        #[test]
        fn wav_loses_nothing(chunks in prop::collection::vec(prop::collection::vec(any::<i16>(), 0..500), 0..20)) {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("a.wav");
            let mut w = AudioWriter::create(&path, Format::Wav, 16000).unwrap();
            for c in &chunks { w.pcm(c).unwrap(); }
            w.finish().unwrap();
            let (rate, back) = read_wav(&path).unwrap();
            prop_assert_eq!(rate, 16000);
            prop_assert_eq!(back, chunks.concat());
        }
    }

    #[test]
    fn a_killed_wav_is_repaired() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        let mut w = AudioWriter::create(&path, Format::Wav, 16000).unwrap();
        w.pcm(&[7; 9000]).unwrap();
        drop(w); // pas de finish : l'app a été tuée
        assert_eq!(repair_wav(&path).unwrap(), 9000);
        assert_eq!(read_wav(&path).unwrap().1.len(), 9000);
    }

    #[test]
    fn existing_audio_is_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        std::fs::write(&path, b"precieux").unwrap();
        assert!(AudioWriter::create(&path, Format::Wav, 16000).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"precieux");
    }

    #[test]
    fn ten_peaks_per_second() {
        let mut m = PeakMeter::new(48000);
        m.push(&vec![0; 48000]);
        m.push(&vec![i16::MIN; 24000]);
        assert_eq!(m.peaks.len(), 15);
        assert_eq!((m.peaks[0], m.peaks[14]), (0, 255));
    }
}
