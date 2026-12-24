//! Cycle de vie d'un enregistrement.
//!
//! Une commande qui n'a pas de sens dans l'état courant est ignorée : un double
//! appui sur « Arrêter » ou une pause reçue trop tard ne peuvent rien casser.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    Idle,
    Recording,
    Paused,
    /// Le son est sauvé, la transcription se termine.
    Finishing,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Start,
    Pause,
    Resume,
    Stop,
    Finished,
}

impl State {
    #[must_use]
    pub fn apply(self, command: Command) -> State {
        use {Command as C, State as S};
        match (self, command) {
            (S::Idle, C::Start) | (S::Paused, C::Resume) => S::Recording,
            (S::Recording, C::Pause) => S::Paused,
            (S::Recording | S::Paused, C::Stop) => S::Finishing,
            (S::Finishing, C::Finished) => S::Done,
            (state, _) => state,
        }
    }

    pub fn accepts_audio(self) -> bool {
        self == State::Recording
    }

    /// Rang dans le cycle : il ne diminue jamais.
    pub fn stage(self) -> u8 {
        match self {
            State::Idle => 0,
            State::Recording | State::Paused => 1,
            State::Finishing => 2,
            State::Done => 3,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            State::Idle => "idle",
            State::Recording => "recording",
            State::Paused => "paused",
            State::Finishing => "finishing",
            State::Done => "done",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ALL: [Command; 5] =
        [Command::Start, Command::Pause, Command::Resume, Command::Stop, Command::Finished];

    /// Toutes les suites de 8 commandes (390 625) : jamais de retour en arrière,
    /// jamais de blocage, le son n'est accepté qu'en enregistrement.
    #[test]
    fn every_sequence_of_eight_commands_is_safe() {
        for n in 0..5usize.pow(8) {
            let (mut s, mut k) = (State::Idle, n);
            for _ in 0..8 {
                let next = s.apply(ALL[k % 5]);
                assert!(next.stage() >= s.stage(), "{s:?} -> {next:?}");
                assert_eq!(next.accepts_audio(), next == State::Recording);
                s = next;
                k /= 5;
            }
            // De n'importe où, Start puis Stop puis Finished mène à la fin.
            let end = s.apply(Command::Start).apply(Command::Stop).apply(Command::Finished);
            assert_eq!(end, State::Done);
        }
    }

    #[test]
    fn pause_and_resume_alternate() {
        let s = State::Idle.apply(Command::Start).apply(Command::Pause);
        assert_eq!(s, State::Paused);
        assert_eq!(s.apply(Command::Pause), State::Paused);
        assert_eq!(s.apply(Command::Resume), State::Recording);
    }
}

/// Mêmes propriétés, prouvées par Kani (`cargo kani -p magneto-core`).
#[cfg(kani)]
mod proofs {
    use super::*;

    fn any_state() -> State {
        match kani::any::<u8>() % 5 {
            0 => State::Idle,
            1 => State::Recording,
            2 => State::Paused,
            3 => State::Finishing,
            _ => State::Done,
        }
    }
    fn any_command() -> Command {
        match kani::any::<u8>() % 5 {
            0 => Command::Start,
            1 => Command::Pause,
            2 => Command::Resume,
            3 => Command::Stop,
            _ => Command::Finished,
        }
    }

    #[kani::proof]
    fn never_goes_back() {
        let s = any_state();
        assert!(s.apply(any_command()).stage() >= s.stage());
    }

    #[kani::proof]
    fn always_reaches_the_end() {
        let s = any_state().apply(Command::Start).apply(Command::Stop).apply(Command::Finished);
        assert!(s == State::Done);
    }
}
