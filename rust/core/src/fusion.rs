//! Réunit les mots reconnus et les tours de parole.
//!
//! Garantie : chaque mot ressort une seule fois, dans l'ordre, avec un seul locuteur.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Word {
    #[serde(rename = "t")]
    pub text: String,
    #[serde(rename = "s")]
    pub start_ms: u64,
    #[serde(rename = "e")]
    pub end_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub speaker: u32,
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Turn {
    pub speaker: u32,
    pub start_ms: u64,
    pub end_ms: u64,
    pub words: Vec<Word>,
}

impl Turn {
    pub fn text(&self) -> String {
        self.words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
    }
}

/// Un silence plus long ouvre un nouveau paragraphe.
const PAUSE_MS: u64 = 2_000;
/// Au-delà, on coupe à la prochaine fin de phrase.
const LONG_TURN_WORDS: usize = 60;
/// Un mot isolé plus court que ça, pris entre deux mots d'une même voix, est une erreur de frontière.
const BLIP_MS: u64 = 400;

/// Durée plausible d'un mot : le modèle donne son début, pas sa fin.
fn longest_ms(text: &str) -> u64 {
    150 + 65 * text.chars().count() as u64
}

/// Mots d'une phrase reconnue.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Phrase {
    pub words: Vec<Word>,
    /// Le premier morceau termine le dernier mot de la phrase précédente.
    pub continues: bool,
}

/// Morceaux de mots du modèle -> mots. Une espace (ou « ▁ ») ouvre un mot.
/// Une ponctuation isolée (« prêt ? ») reste avec le mot qui la précède.
pub fn phrase_from_tokens(tokens: &[String], times_ms: &[u64]) -> Phrase {
    let mut out = Phrase::default();
    let (mut first, mut space) = (true, false);
    for (token, &at) in tokens.iter().zip(times_ms) {
        let piece = token.trim_matches([' ', '▁']);
        let spaced = std::mem::take(&mut space) || token.starts_with([' ', '▁']);
        if piece.is_empty() {
            space = true; // espace seule : elle ouvre le morceau suivant
            continue;
        }
        let mark = piece.chars().all(|c| c.is_ascii_punctuation() || "…»–—".contains(c)) && !piece.starts_with(['«', '(', '"']);
        let opens = spaced && !mark;
        if std::mem::take(&mut first) {
            out.continues = !opens;
        }
        match out.words.last_mut() {
            Some(last) if !opens => {
                if mark && piece.starts_with(['?', '!', ':', ';', '»']) && !last.text.ends_with(['?', '!']) && spaced {
                    last.text.push('\u{a0}');
                }
                last.text.push_str(piece);
            }
            _ => out.words.push(Word { text: piece.to_owned(), start_ms: at, end_ms: at }),
        }
    }
    for i in 0..out.words.len() {
        let next = out.words.get(i + 1).map_or(u64::MAX, |w| w.start_ms);
        let w = &mut out.words[i];
        w.end_ms = (w.start_ms + longest_ms(&w.text)).min(next).max(w.start_ms);
    }
    out
}

/// Ajoute une phrase à la suite, en recollant un mot coupé en deux.
pub fn append(words: &mut Vec<Word>, phrase: Phrase) {
    let mut new = phrase.words.into_iter();
    if phrase.continues {
        if let (Some(last), Some(head)) = (words.last_mut(), new.as_slice().first()) {
            if head.start_ms.saturating_sub(last.end_ms) < 1500 {
                last.text.push_str(&head.text);
                last.end_ms = head.end_ms.max(last.end_ms);
                new.next();
            }
        }
    }
    words.extend(new);
}

fn overlap(w: &Word, s: &Span) -> u64 {
    w.end_ms.min(s.end_ms).saturating_sub(w.start_ms.max(s.start_ms))
}

fn distance(w: &Word, s: &Span) -> u64 {
    s.start_ms.saturating_sub(w.end_ms).max(w.start_ms.saturating_sub(s.end_ms))
}

/// Locuteur de chaque mot, avec les numéros des tours de parole.
fn assign_raw(words: &[Word], spans: &[Span]) -> Vec<u32> {
    let mut raw: Vec<u32> = words
        .iter()
        .map(|w| {
            spans
                .iter()
                .max_by_key(|s| (overlap(w, s), std::cmp::Reverse(distance(w, s))))
                .map_or(0, |s| s.speaker)
        })
        .collect();
    for i in 1..raw.len().saturating_sub(1) {
        let short = words[i].end_ms - words[i].start_ms < BLIP_MS;
        if short && raw[i - 1] == raw[i + 1] {
            raw[i] = raw[i - 1];
        }
    }
    raw
}

/// Locuteur de chaque mot, numéroté par ordre d'apparition.
pub fn assign(words: &[Word], spans: &[Span]) -> Vec<u32> {
    let raw = assign_raw(words, spans);
    let mut order: Vec<u32> = Vec::new();
    raw.iter()
        .map(|s| match order.iter().position(|o| o == s) {
            Some(i) => i as u32,
            None => {
                order.push(*s);
                order.len() as u32 - 1
            }
        })
        .collect()
}

pub fn turns(words: Vec<Word>, spans: &[Span]) -> Vec<Turn> {
    let speakers = assign(&words, spans);
    group(words, speakers)
}

/// Comme `turns`, sans renuméroter : quand on remplace un texte, les voix déjà
/// nommées gardent leur numéro.
pub fn turns_keeping(words: Vec<Word>, spans: &[Span]) -> Vec<Turn> {
    let speakers = assign_raw(&words, spans);
    group(words, speakers)
}

fn group(words: Vec<Word>, speakers: Vec<u32>) -> Vec<Turn> {
    let mut out: Vec<Turn> = Vec::new();
    for (word, speaker) in words.into_iter().zip(speakers) {
        let joins = out.last().is_some_and(|t| {
            let sentence_over = t.words.last().is_some_and(|w| w.text.ends_with(['.', '?', '!', '…']));
            t.speaker == speaker
                && word.start_ms.saturating_sub(t.end_ms) < PAUSE_MS
                && !(sentence_over && t.words.len() >= LONG_TURN_WORDS)
        });
        match out.last_mut() {
            Some(turn) if joins => {
                turn.end_ms = turn.end_ms.max(word.end_ms);
                turn.words.push(word);
            }
            _ => out.push(Turn { speaker, start_ms: word.start_ms, end_ms: word.end_ms, words: vec![word] }),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn w(text: &str, start_ms: u64, end_ms: u64) -> Word {
        Word { text: text.into(), start_ms, end_ms }
    }

    fn phrase(tokens: &[&str], times: &[u64]) -> Phrase {
        phrase_from_tokens(&tokens.iter().map(|t| t.to_string()).collect::<Vec<_>>(), times)
    }
    fn texts(words: &[Word]) -> Vec<&str> {
        words.iter().map(|w| w.text.as_str()).collect()
    }

    #[test]
    fn tokens_become_words() {
        let p = phrase(&[" Bon", "jour", ",", "▁ça", " va", " ?", " ", "Ou", "i", "."], &[0, 80, 160, 900, 1000, 1100, 2000, 2000, 2050, 2100]);
        assert_eq!(texts(&p.words), ["Bonjour,", "ça", "va\u{a0}?", "Oui."]);
        assert!(!p.continues);
        assert!(p.words.windows(2).all(|p| p[0].end_ms <= p[1].start_ms));
        // Un mot ne s'étire pas dans le silence qui suit.
        assert!(p.words[2].end_ms < 1600);
    }

    #[test]
    fn a_word_cut_between_two_phrases_is_joined() {
        let mut words = phrase(&[" des", " pro"], &[0, 200]).words;
        append(&mut words, phrase(&["blèmes", " graves"], &[500, 900]));
        append(&mut words, phrase(&[" Bien"], &[1800]));
        assert_eq!(texts(&words), ["des", "problèmes", "graves", "Bien"]);
    }

    #[test]
    fn speakers_are_split_and_numbered_by_appearance() {
        let words = vec![w("Bonjour.", 0, 400), w("Salut", 1000, 1300), w("toi.", 1300, 1700)];
        let spans = [
            Span { speaker: 7, start_ms: 0, end_ms: 700 },
            Span { speaker: 2, start_ms: 900, end_ms: 2000 },
        ];
        let t = turns(words, &spans);
        assert_eq!(t.len(), 2);
        assert_eq!((t[0].speaker, t[1].speaker), (0, 1));
        assert_eq!(t[1].text(), "Salut toi.");
    }

    #[test]
    fn replacing_text_keeps_voice_numbers() {
        let words = vec![w("Oui", 1000, 1300)];
        let spans = [Span { speaker: 0, start_ms: 0, end_ms: 500 }, Span { speaker: 1, start_ms: 900, end_ms: 2000 }];
        assert_eq!(turns_keeping(words.clone(), &spans)[0].speaker, 1);
        assert_eq!(turns(words, &spans)[0].speaker, 0);
    }

    #[test]
    fn a_lone_short_word_does_not_split_a_sentence() {
        let words = vec![w("on", 0, 200), w("le", 200, 300), w("fait", 300, 700)];
        let spans = [
            Span { speaker: 0, start_ms: 0, end_ms: 190 },
            Span { speaker: 1, start_ms: 200, end_ms: 300 },
            Span { speaker: 0, start_ms: 310, end_ms: 900 },
        ];
        assert_eq!(turns(words, &spans).len(), 1);
    }

    proptest! {
        #[test]
        fn every_word_comes_out_once_in_order(
            lens in prop::collection::vec((0u64..3000, 1u64..900), 0..150),
            cuts in prop::collection::vec((0u32..5, 0u64..200_000, 1u64..9000), 0..30),
        ) {
            let mut at = 0;
            let words: Vec<Word> = lens.iter().enumerate().map(|(i, (gap, len))| {
                at += gap;
                let word = w(&format!("m{i}"), at, at + len);
                at += len;
                word
            }).collect();
            let spans: Vec<Span> = cuts.iter()
                .map(|&(speaker, s, l)| Span { speaker, start_ms: s, end_ms: s + l }).collect();
            let t = turns(words.clone(), &spans);
            let back: Vec<Word> = t.iter().flat_map(|t| t.words.clone()).collect();
            prop_assert_eq!(back, words);
            prop_assert!(t.iter().all(|t| !t.words.is_empty() && t.start_ms <= t.end_ms));
            let seen = t.iter().fold(0, |max, t| { assert!(t.speaker <= max); max.max(t.speaker + 1) });
            prop_assert!(seen <= 5);
        }
    }
}
