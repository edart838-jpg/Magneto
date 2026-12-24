//! Exports TXT, SRT et JSON. Le son est exporté tel quel par l'app.

use crate::store::Detail;
use anyhow::{bail, Result};
use std::fmt::Write;

pub fn render(d: &Detail, format: &str) -> Result<String> {
    match format {
        "txt" => Ok(txt(d)),
        "srt" => Ok(srt(d)),
        "json" => Ok(serde_json::to_string_pretty(d)?),
        other => bail!("export inconnu : {other}"),
    }
}

/// Le nom des voix n'a d'intérêt que s'il y en a plusieurs.
fn name(d: &Detail, speaker: u32) -> Option<&str> {
    (d.speakers.len() > 1).then(|| d.speakers[speaker as usize].as_str())
}

fn clock(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

fn txt(d: &Detail) -> String {
    let mut out = format!("{}\n", d.recording.title);
    for t in &d.turns {
        let who = name(d, t.turn.speaker).map(|n| format!(" {n}")).unwrap_or_default();
        let _ = write!(out, "\n[{}]{who}\n{}\n", clock(t.turn.start_ms), t.text);
    }
    out
}

fn srt_time(ms: u64) -> String {
    format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

/// Sous-titres de 80 caractères et 6 secondes au plus, sur deux lignes.
fn srt(d: &Detail) -> String {
    let mut cues: Vec<(u64, u64, String)> = Vec::new();
    for t in &d.turns {
        let mut line = String::new();
        let (mut from, mut to) = (0, 0);
        let mut first = true;
        for w in &t.turn.words {
            let full = line.chars().count() + 1 + w.text.chars().count() > 80;
            if !line.is_empty() && (full || w.end_ms.saturating_sub(from) > 6000) {
                cues.push((from, to, std::mem::take(&mut line)));
            }
            if line.is_empty() {
                from = w.start_ms;
                if first {
                    if let Some(n) = name(d, t.turn.speaker) {
                        let _ = write!(line, "{n} :");
                    }
                    first = false;
                }
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(&w.text);
            to = w.end_ms;
        }
        if !line.is_empty() {
            cues.push((from, to, line));
        }
    }
    let mut out = String::new();
    for i in 0..cues.len() {
        // Lisible au moins une seconde, sans mordre sur le suivant.
        let next = cues.get(i + 1).map_or(u64::MAX, |c| c.0);
        let (from, to, text) = &cues[i];
        let to = (*to).max(from + 1000).min(next).max(from + 1);
        let _ = write!(out, "{}\n{} --> {}\n{}\n\n", i + 1, srt_time(*from), srt_time(to), two_lines(text));
    }
    out
}

fn two_lines(text: &str) -> String {
    let len = text.chars().count();
    if len <= 42 {
        return text.to_owned();
    }
    let middle = text
        .char_indices()
        .enumerate()
        .filter(|(_, (_, c))| *c == ' ')
        .min_by_key(|(n, _)| n.abs_diff(len / 2))
        .map(|(_, (byte, _))| byte);
    match middle {
        Some(at) => format!("{}\n{}", &text[..at], &text[at + 1..]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fusion::{Turn, Word};
    use crate::store::{Recording, SavedTurn};

    fn detail(texts: &[(u32, &str)]) -> Detail {
        let mut at = 0;
        let turns = texts.iter().map(|(speaker, text)| {
            let words: Vec<Word> = text.split(' ').map(|t| {
                at += 400;
                Word { text: t.into(), start_ms: at - 400, end_ms: at }
            }).collect();
            let turn = Turn { speaker: *speaker, start_ms: words[0].start_ms, end_ms: at, words };
            SavedTurn { text: turn.text(), turn }
        }).collect();
        let voices = texts.iter().map(|t| t.0 + 1).max().unwrap_or(0);
        Detail {
            recording: Recording {
                id: "a".into(), title: "Réunion".into(), created_ms: 0, duration_ms: at as i64, file: String::new(),
                format: "m4a".into(), language: "fr".into(), transcribe: true, diarize: true, status: "ready".into(),
                size: 0, deleted_ms: None, voices: voices.into(), preview: String::new(),
            },
            turns, speakers: (1..=voices).map(|n| format!("Voix {n}")).collect(), peaks: vec![], marks: vec![], analyses: vec![],
        }
    }

    #[test]
    fn txt_names_voices_only_when_there_are_several() {
        assert!(txt(&detail(&[(0, "Bonjour."), (1, "Salut.")])).contains("[00:00] Voix 1\nBonjour.\n"));
        assert!(!txt(&detail(&[(0, "Bonjour.")])).contains("Voix"));
    }

    #[test]
    fn srt_keeps_every_word_and_never_overlaps() {
        let long = (0..90).map(|i| format!("mot{i}")).collect::<Vec<_>>().join(" ");
        let out = srt(&detail(&[(0, &long)]));
        let cues: Vec<&str> = out.trim().split("\n\n").collect();
        let mut words = vec![];
        let mut last = String::new();
        for (i, cue) in cues.iter().enumerate() {
            let mut lines = cue.lines();
            assert_eq!(lines.next().unwrap(), (i + 1).to_string());
            let (from, to) = lines.next().unwrap().split_once(" --> ").unwrap();
            assert!(from < to && last.as_str() <= from);
            last = to.into();
            for l in lines { words.extend(l.split(' ').map(String::from)); }
        }
        assert_eq!(words.join(" "), long);
    }

    #[test]
    fn times_and_formats() {
        assert_eq!(srt_time(3_661_007), "01:01:01,007");
        assert_eq!(clock(3_661_000), "1:01:01");
        assert!(render(&detail(&[]), "json").unwrap().contains("\"title\": \"Réunion\""));
        assert!(render(&detail(&[]), "pdf").is_err());
    }
}
