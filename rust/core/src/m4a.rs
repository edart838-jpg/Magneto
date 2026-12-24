//! Met des trames ADTS dans un fichier M4A, sans réencoder.
//! L'index est placé au début : la lecture démarre et se déplace aussitôt.

use crate::audio::RATES;
use anyhow::{bail, Context, Result};
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

const FRAME: u32 = 1024;
/// Trames par bloc, soit environ une seconde à 48 kHz.
const PER_CHUNK: usize = 47;

struct Scan {
    rate: u32,
    rate_index: u8,
    sizes: Vec<u32>,
}

/// Lit les trames une à une. Une dernière trame tronquée est abandonnée.
fn each_frame(path: &Path, mut f: impl FnMut(u8, &[u8]) -> Result<()>) -> Result<()> {
    let mut input = BufReader::with_capacity(1 << 16, File::open(path)?);
    let (mut head, mut body) = ([0u8; 7], Vec::new());
    while input.read_exact(&mut head).is_ok() {
        if head[0] != 0xFF || head[1] & 0xF6 != 0xF0 {
            bail!("flux AAC désynchronisé");
        }
        let len = (usize::from(head[3] & 3) << 11) | (usize::from(head[4]) << 3) | usize::from(head[5] >> 5);
        let header = if head[1] & 1 == 1 { 7 } else { 9 };
        if len <= header {
            bail!("trame AAC vide");
        }
        body.resize(len - 7, 0);
        if input.read_exact(&mut body).is_err() {
            break;
        }
        f((head[2] >> 2) & 15, &body[header - 7..])?;
    }
    Ok(())
}

fn scan(path: &Path) -> Result<Scan> {
    let (mut sizes, mut index) = (Vec::new(), None);
    each_frame(path, |i, payload| {
        index.get_or_insert(i);
        sizes.push(payload.len() as u32);
        Ok(())
    })?;
    let rate_index = index.context("aucun son enregistré")?;
    let rate = *RATES.get(usize::from(rate_index)).context("cadence AAC inconnue")?;
    Ok(Scan { rate, rate_index, sizes })
}

fn atom(kind: &[u8; 4], parts: &[&[u8]]) -> Vec<u8> {
    let len: usize = 8 + parts.iter().map(|p| p.len()).sum::<usize>();
    let mut out = Vec::with_capacity(len);
    out.extend((len as u32).to_be_bytes());
    out.extend(kind);
    parts.iter().for_each(|p| out.extend(*p));
    out
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

const MATRIX: [u32; 9] = [0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000];

fn moov(s: &Scan, data_start: u32) -> Vec<u8> {
    let frames = s.sizes.len() as u32;
    let duration = frames * FRAME;
    let total: u32 = s.sizes.iter().sum();
    let bitrate = (u64::from(total) * 8 * u64::from(s.rate) / u64::from(duration)) as u32;

    let mvhd = atom(b"mvhd", &[
        &words(&[0, 0, 0, s.rate, duration, 0x10000, 0x0100_0000, 0, 0]),
        &words(&MATRIX), &words(&[0, 0, 0, 0, 0, 0, 2]),
    ]);
    let tkhd = atom(b"tkhd", &[
        &words(&[7, 0, 0, 1, 0, duration, 0, 0, 0, 0x0100_0000]),
        &words(&MATRIX), &words(&[0, 0]),
    ]);
    // Langue « und ».
    let mdhd = atom(b"mdhd", &[&words(&[0, 0, 0, s.rate, duration, 0x55C4_0000])]);
    let hdlr = atom(b"hdlr", &[&words(&[0, 0]), b"soun", &words(&[0, 0, 0]), b"Son\0"]);
    let smhd = atom(b"smhd", &[&words(&[0, 0])]);
    let dref = atom(b"dref", &[&words(&[0, 1]), &atom(b"url ", &[&words(&[1])])]);
    let dinf = atom(b"dinf", &[&dref]);

    // AudioSpecificConfig : AAC-LC, cadence, mono.
    let asc = [(2 << 3) | (s.rate_index >> 1), (s.rate_index << 7) | (1 << 3)];
    let mut esds = vec![0, 0, 0, 0, 3, 25, 0, 0, 0, 4, 17, 0x40, 0x15, 0, 0, 0];
    esds.extend(words(&[bitrate, bitrate]));
    esds.extend([5, 2, asc[0], asc[1], 6, 1, 2]);
    let mp4a = atom(b"mp4a", &[
        &words(&[0, 1, 0, 0]), &[0, 1, 0, 16, 0, 0, 0, 0], &words(&[s.rate << 16]),
        &atom(b"esds", &[&esds]),
    ]);
    let stsd = atom(b"stsd", &[&words(&[0, 1]), &mp4a]);
    let stts = atom(b"stts", &[&words(&[0, 1, frames, FRAME])]);

    let full = s.sizes.len() / PER_CHUNK;
    let rest = s.sizes.len() % PER_CHUNK;
    let mut runs = vec![];
    if full > 0 { runs.extend([1, PER_CHUNK as u32, 1]); }
    if rest > 0 { runs.extend([full as u32 + 1, rest as u32, 1]); }
    let stsc = atom(b"stsc", &[&words(&[0, runs.len() as u32 / 3]), &words(&runs)]);
    let stsz = atom(b"stsz", &[&words(&[0, 0, frames]), &words(&s.sizes)]);
    let mut offset = data_start;
    let offsets: Vec<u32> = s.sizes.chunks(PER_CHUNK).map(|c| {
        let here = offset;
        offset += c.iter().sum::<u32>();
        here
    }).collect();
    let stco = atom(b"stco", &[&words(&[0, offsets.len() as u32]), &words(&offsets)]);

    let stbl = atom(b"stbl", &[&stsd, &stts, &stsc, &stsz, &stco]);
    let minf = atom(b"minf", &[&smhd, &dinf, &stbl]);
    let mdia = atom(b"mdia", &[&mdhd, &hdlr, &minf]);
    atom(b"moov", &[&mvhd, &atom(b"trak", &[&tkhd, &mdia])])
}

/// Convertit `adts` en `m4a`. Rend la durée en millisecondes.
/// Le fichier final n'apparaît qu'une fois complet.
pub fn from_adts(adts: &Path, m4a: &Path) -> Result<u64> {
    let s = scan(adts)?;
    let total: u64 = s.sizes.iter().map(|&n| u64::from(n)).sum();
    if total > u64::from(u32::MAX) / 2 {
        bail!("enregistrement trop long pour un M4A");
    }
    let ftyp = atom(b"ftyp", &[b"M4A ", &words(&[0]), b"M4A mp42isom"]);
    let size = moov(&s, 0).len();
    let moov = moov(&s, (ftyp.len() + size + 8) as u32);

    let part = m4a.with_extension("part");
    let mut out = BufWriter::new(File::create(&part)?);
    out.write_all(&ftyp)?;
    out.write_all(&moov)?;
    out.write_all(&(total as u32 + 8).to_be_bytes())?;
    out.write_all(b"mdat")?;
    each_frame(adts, |_, payload| Ok(out.write_all(payload)?))?;
    out.into_inner().map_err(|e| e.into_error())?.sync_all()?;
    std::fs::rename(&part, m4a)?;
    Ok(s.sizes.len() as u64 * u64::from(FRAME) * 1000 / u64::from(s.rate))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{AudioWriter, Format};

    fn adts(dir: &Path, frames: usize) -> std::path::PathBuf {
        let path = dir.join("a.aac");
        let mut w = AudioWriter::create(&path, Format::M4a, 48000).unwrap();
        for i in 0..frames { w.aac(&vec![i as u8; 100 + i % 300]).unwrap(); }
        w.finish().unwrap();
        path
    }

    #[test]
    fn payload_is_copied_exactly_for_every_chunk_shape() {
        for frames in [1, 46, 47, 48, 94, 1000] {
            let dir = tempfile::tempdir().unwrap();
            let (src, dst) = (adts(dir.path(), frames), dir.path().join("a.m4a"));
            assert_eq!(from_adts(&src, &dst).unwrap(), frames as u64 * 1024 * 1000 / 48000);
            let file = std::fs::read(&dst).unwrap();
            let expected: Vec<u8> = (0..frames).flat_map(|i| vec![i as u8; 100 + i % 300]).collect();
            assert!(file.ends_with(&expected));
            // Chaque décalage de l'index tombe dans les données.
            let at = file.windows(4).position(|w| w == b"stco").unwrap();
            let first = u32::from_be_bytes(file[at + 12..at + 16].try_into().unwrap()) as usize;
            assert_eq!(first, file.len() - expected.len());
        }
    }

    #[test]
    fn a_truncated_last_frame_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let src = adts(dir.path(), 10);
        let data = std::fs::read(&src).unwrap();
        std::fs::write(&src, &data[..data.len() - 5]).unwrap();
        assert_eq!(from_adts(&src, &dir.path().join("a.m4a")).unwrap(), 9 * 1024 * 1000 / 48000);
    }

    #[test]
    fn silence_file_is_an_error_not_a_panic() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("a.aac");
        std::fs::write(&src, b"").unwrap();
        assert!(from_adts(&src, &dir.path().join("a.m4a")).is_err());
    }
}
