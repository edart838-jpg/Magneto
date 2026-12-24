//! Découpe un long son en morceaux que le modèle précis sait traiter,
//! en coupant dans les silences pour ne pas trancher un mot.

use crate::MODEL_RATE;

/// Longueur maximale d'un morceau : 25 s.
pub const MAX_SEGMENT: usize = MODEL_RATE as usize * 25;
/// On ne cherche pas de coupure avant 15 s.
pub const MIN_SEGMENT: usize = MODEL_RATE as usize * 15;
/// Fenêtre dans laquelle on mesure le silence : 200 ms.
const FRAME: usize = MODEL_RATE as usize / 5;
const STEP: usize = FRAME / 4;

/// Où couper `sound`, qui commence un morceau. Un son assez court reste entier.
/// Sinon, la coupure tombe au milieu de l'instant le plus calme entre 15 et 25 s.
pub fn next_cut(sound: &[i16]) -> usize {
    if sound.len() <= MAX_SEGMENT {
        return sound.len();
    }
    let energy = |at: usize| sound[at..at + FRAME].iter().map(|&s| u64::from(s.unsigned_abs())).sum::<u64>();
    // À égalité, le dernier instant : des morceaux longs donnent plus de contexte.
    (MIN_SEGMENT..=MAX_SEGMENT - FRAME)
        .step_by(STEP)
        .min_by_key(|&at| (energy(at), std::cmp::Reverse(at)))
        .map_or(MAX_SEGMENT, |at| at + FRAME / 2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn short_sound_stays_whole() {
        assert_eq!(next_cut(&[]), 0);
        assert_eq!(next_cut(&vec![100; MAX_SEGMENT]), MAX_SEGMENT);
    }

    #[test]
    fn the_cut_falls_in_the_silence() {
        let rate = MODEL_RATE as usize;
        let mut sound = vec![8000i16; rate * 40];
        sound[rate * 18..rate * 19].fill(0);
        let cut = next_cut(&sound);
        assert!(cut > rate * 18 && cut < rate * 19, "{cut}");
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(32))]
        #[test]
        fn pieces_are_bounded_and_cover_everything(seed in any::<u32>(), len in 0usize..MAX_SEGMENT * 3) {
            let mut x = seed | 1;
            let sound: Vec<i16> = (0..len).map(|_| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; x as i16 }).collect();
            let mut at = 0;
            while at < len {
                let cut = next_cut(&sound[at..]);
                prop_assert!(cut > 0 && cut <= MAX_SEGMENT);
                prop_assert!(cut == len - at || cut >= MIN_SEGMENT);
                at += cut;
            }
            prop_assert_eq!(at, len);
        }
    }
}
