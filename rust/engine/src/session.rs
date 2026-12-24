//! Un enregistrement, du micro à la bibliothèque.
//!
//! Le fil du micro n'écrit que sur le disque : le son, et une copie 16 kHz.
//! La transcription lit cette copie à son rythme. Si l'IA est lente, le texte
//! prend du retard, mais aucun son n'est perdu et la mémoire n'augmente pas.
//! La même copie permet de reprendre après un arrêt brutal.

use crate::asr::Transcriber;
use crate::models::Models;
use crate::precise;
use crate::voices::{Clusters, SAME_VOICE_SHORT};
use anyhow::{bail, ensure, Context, Result};
use magneto_core::analysis::{self, Analysis, Registry};
use magneto_core::audio::{pcm_bytes, repair_wav, AudioWriter, Decimator, Format, PeakMeter};
use magneto_core::fusion::{append, turns, turns_keeping, Phrase, Span, Word};
use magneto_core::state::{Command, State};
use magneto_core::store::{Recording, Store};
use magneto_core::segment::{next_cut, MAX_SEGMENT};
use magneto_core::{m4a, MODEL_RATE};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;

const PER_MS: u64 = MODEL_RATE as u64 / 1000;
/// Le son est donné au modèle par blocs de 200 ms.
const BLOCK: usize = MODEL_RATE as usize / 5;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Debug, Deserialize)]
pub struct Options {
    pub id: String,
    pub title: String,
    pub created_ms: i64,
    pub language: String,
    pub format: String,
    pub rate: u32,
    pub transcribe: bool,
    pub diarize: bool,
}

/// Phrase transcrite en direct.
#[derive(Clone, Debug, Serialize)]
pub struct Line {
    pub speaker: u32,
    pub start_ms: u64,
    pub text: String,
}

#[derive(Default)]
struct Live {
    lines: Vec<Line>,
    partial: String,
    read: u64,
    /// `None` tant que la transcription n'est pas finie.
    voices: Option<f32>,
    /// Avancement de la seconde passe.
    precise: Option<f32>,
    error: Option<String>,
    finished: bool,
}

/// Transcription d'un enregistrement, en direct ou après coup.
struct Job {
    id: String,
    language: String,
    diarize: bool,
    /// Seconde passe avec le modèle précis, sur un texte déjà enregistré.
    refine: bool,
    /// Échantillons 16 kHz disponibles, et fin du son.
    written: Mutex<(u64, bool)>,
    more: Condvar,
    live: Mutex<Live>,
}

impl Job {
    fn new(r: &Recording, written: u64, done: bool, refine: bool) -> Arc<Self> {
        Arc::new(Self {
            id: r.id.clone(),
            language: r.language.clone(),
            diarize: r.diarize,
            refine,
            written: Mutex::new((written, done)),
            more: Condvar::new(),
            live: Mutex::default(),
        })
    }
    fn advance(&self, samples: u64, done: bool) {
        let mut w = lock(&self.written);
        w.0 += samples;
        w.1 |= done;
        self.more.notify_all();
    }
    /// Attend du son au-delà de `read`, ou la fin.
    fn wait(&self, read: u64) -> (u64, bool) {
        let mut w = lock(&self.written);
        while w.0 <= read && !w.1 {
            w = self.more.wait(w).unwrap_or_else(|e| e.into_inner());
        }
        *w
    }
}

struct Mic {
    state: State,
    writer: AudioWriter,
    decimator: Decimator,
    sidecar: Option<File>,
    peaks: PeakMeter,
    samples: u64,
    rate: u32,
    marks: Vec<u64>,
    scratch: Vec<i16>,
}

struct Session {
    recording: Recording,
    format: Format,
    mic: Mutex<Mic>,
    job: Option<Arc<Job>>,
}

struct Inner {
    store: Store,
    models: Models,
    session: Mutex<Option<Arc<Session>>>,
    jobs: Mutex<Vec<Arc<Job>>>,
    analyzers: Mutex<Registry>,
    cancel_analysis: AtomicBool,
    /// Vrai dans l'app Pro : chaque transcription attend ensuite sa seconde passe.
    two_passes: AtomicBool,
}

#[derive(Clone)]
pub struct Engine(Arc<Inner>);

#[derive(Serialize)]
pub struct Snapshot {
    pub state: &'static str,
    pub id: Option<String>,
    pub ms: u64,
    pub marks: Vec<u64>,
    /// Phrases à partir de l'indice demandé.
    pub lines: Vec<Line>,
    pub total_lines: usize,
    pub partial: String,
    /// Retard du texte sur le son.
    pub lag_ms: u64,
    pub model_ready: bool,
    pub error: Option<String>,
}

#[derive(Serialize)]
pub struct Progress {
    pub id: String,
    pub stage: &'static str,
    pub progress: f32,
}

#[derive(Serialize)]
pub struct Pending {
    pub id: String,
    pub language: String,
    pub diarize: bool,
    /// Il ne reste que la seconde passe.
    pub refine: bool,
}

impl Engine {
    pub fn open(dir: &Path) -> Result<Self> {
        Ok(Self(Arc::new(Inner {
            store: Store::open(dir)?,
            models: Models::default(),
            session: Mutex::default(),
            jobs: Mutex::default(),
            analyzers: Mutex::default(),
            cancel_analysis: AtomicBool::new(false),
            two_passes: AtomicBool::new(false),
        })))
    }

    pub fn store(&self) -> &Store {
        &self.0.store
    }
    pub fn models(&self) -> &Models {
        &self.0.models
    }

    fn session(&self) -> Result<Arc<Session>> {
        lock(&self.0.session).clone().context("aucun enregistrement en cours")
    }

    pub fn start(&self, o: &Options) -> Result<()> {
        let mut current = lock(&self.0.session);
        if current.as_ref().is_some_and(|s| lock(&s.mic).state.stage() == 1) {
            bail!("un enregistrement est déjà en cours");
        }
        ensure!(!o.id.is_empty() && o.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'), "identifiant invalide");
        let format = Format::parse(&o.format)?;
        let store = &self.0.store;
        let recording = Recording {
            id: o.id.clone(), title: o.title.clone(), created_ms: o.created_ms, duration_ms: 0,
            file: format!("{}.{}", o.id, format.live_extension()), format: format.name().into(),
            language: o.language.clone(), transcribe: o.transcribe, diarize: o.transcribe && o.diarize,
            status: "recording".into(), size: 0, deleted_ms: None, voices: 0, preview: String::new(),
        };
        let decimator = Decimator::new(o.rate)?;
        let writer = AudioWriter::create(&store.path(&recording.file), format, o.rate)?;
        let sidecar = o.transcribe.then(|| File::create(store.sidecar(&o.id))).transpose()?;
        store.create(&recording)?;
        let job = o.transcribe.then(|| Job::new(&recording, 0, false, false));
        if let Some(job) = &job {
            self.0.models.clear_error();
            self.spawn(job.clone())?;
        }
        *current = Some(Arc::new(Session {
            recording,
            format,
            mic: Mutex::new(Mic {
                state: State::Idle.apply(Command::Start),
                writer, decimator, sidecar, peaks: PeakMeter::new(o.rate),
                samples: 0, rate: o.rate, marks: Vec::new(), scratch: Vec::new(),
            }),
            job,
        }));
        Ok(())
    }

    /// Son du micro. En pause, il est ignoré.
    pub fn push_pcm(&self, pcm: &[i16]) -> Result<()> {
        let s = self.session()?;
        let mut guard = lock(&s.mic);
        let m = &mut *guard;
        if !m.state.accepts_audio() {
            return Ok(());
        }
        m.writer.pcm(pcm)?;
        m.samples += pcm.len() as u64;
        m.peaks.push(pcm);
        if let (Some(file), Some(job)) = (&mut m.sidecar, &s.job) {
            m.scratch.clear();
            m.decimator.process(pcm, &mut m.scratch);
            file.write_all(&pcm_bytes(&m.scratch))?;
            job.advance(m.scratch.len() as u64, false);
        }
        Ok(())
    }

    /// Trame AAC. Acceptée aussi en pause : l'encodeur a un léger retard.
    pub fn push_aac(&self, frame: &[u8]) -> Result<()> {
        let s = self.session()?;
        let mut m = lock(&s.mic);
        if m.state.stage() == 1 {
            m.writer.aac(frame)?;
        }
        Ok(())
    }

    fn command(&self, c: Command) -> Result<()> {
        let s = self.session()?;
        let mut m = lock(&s.mic);
        m.state = m.state.apply(c);
        Ok(())
    }
    pub fn pause(&self) -> Result<()> {
        self.command(Command::Pause)
    }
    pub fn resume(&self) -> Result<()> {
        self.command(Command::Resume)
    }

    pub fn mark(&self) -> Result<()> {
        let s = self.session()?;
        let mut m = lock(&s.mic);
        if m.state.stage() == 1 {
            let at = m.samples * 1000 / u64::from(m.rate);
            if m.marks.last() != Some(&at) {
                m.marks.push(at);
                self.0.store.set_marks(&s.recording.id, &m.marks)?;
            }
        }
        Ok(())
    }

    /// Le son est sur le disque au retour ; le texte se termine en arrière-plan.
    pub fn stop(&self) -> Result<String> {
        let s = self.session()?;
        let mut m = lock(&s.mic);
        if m.state.stage() != 1 {
            return Ok(s.recording.id.clone());
        }
        m.state = m.state.apply(Command::Stop);
        m.writer.finish()?;
        if let Some(f) = m.sidecar.take() {
            f.sync_all()?;
        }
        let ms = m.samples * 1000 / u64::from(m.rate);
        let status = if s.job.is_some() { "processing" } else { "ready" };
        let saved = self.finalize(&s.recording, s.format, ms, &m.peaks.peaks, &m.marks, status);
        if let Some(job) = &s.job {
            job.advance(0, true);
        } else {
            m.state = m.state.apply(Command::Finished);
        }
        saved?;
        Ok(s.recording.id.clone())
    }

    fn finalize(&self, r: &Recording, format: Format, ms: u64, peaks: &[u8], marks: &[u64], status: &str) -> Result<()> {
        let store = &self.0.store;
        let live = store.path(&r.file);
        let file = match format {
            Format::Wav => r.file.clone(),
            Format::M4a => {
                let name = format!("{}.m4a", r.id);
                m4a::from_adts(&live, &store.path(&name))?;
                name
            }
        };
        store.audio_saved(&r.id, &file, ms, peaks, marks, status)?;
        if file != r.file {
            std::fs::remove_file(live)?;
        }
        Ok(())
    }

    pub fn snapshot(&self, from: usize) -> Snapshot {
        let Ok(s) = self.session() else {
            return Snapshot {
                state: State::Idle.name(), id: None, ms: 0, marks: vec![], lines: vec![], total_lines: 0,
                partial: String::new(), lag_ms: 0, model_ready: false, error: None,
            };
        };
        let (mut state, ms, marks) = {
            let m = lock(&s.mic);
            (m.state, m.samples * 1000 / u64::from(m.rate), m.marks.clone())
        };
        let mut out = Snapshot {
            state: "", id: Some(s.recording.id.clone()), ms, marks, lines: vec![], total_lines: 0,
            partial: String::new(), lag_ms: 0, model_ready: false, error: None,
        };
        if let Some(job) = &s.job {
            let written = lock(&job.written).0;
            let live = lock(&job.live);
            out.lines = live.lines.get(from..).unwrap_or_default().to_vec();
            out.total_lines = live.lines.len();
            out.partial = live.partial.clone();
            out.lag_ms = written.saturating_sub(live.read) / PER_MS;
            out.model_ready = live.finished || self.0.models.has(&job.language, job.diarize);
            out.error = live.error.clone();
            if live.finished {
                state = state.apply(Command::Finished);
            }
        }
        out.state = state.name();
        out
    }

    /// Traitements en cours, enregistrement actif compris.
    pub fn progress(&self) -> Vec<Progress> {
        lock(&self.0.jobs)
            .iter()
            .map(|job| {
                let written = lock(&job.written).0.max(1);
                let live = lock(&job.live);
                let (stage, progress) = match (live.precise, live.voices) {
                    (Some(p), _) => ("precise", p),
                    (None, Some(p)) => ("voices", p),
                    (None, None) => ("text", live.read as f32 / written as f32),
                };
                Progress { id: job.id.clone(), stage, progress }
            })
            .collect()
    }

    /// Au lancement : répare le son des enregistrements interrompus et rend
    /// ceux dont le texte reste à faire.
    pub fn recover(&self) -> Result<Vec<Pending>> {
        let store = &self.0.store;
        let busy: Vec<String> = lock(&self.0.jobs).iter().map(|j| j.id.clone()).collect();
        let active = self.session().ok().map(|s| s.recording.id.clone());
        for r in store.with_status("recording")? {
            if active.as_deref() == Some(&r.id) {
                continue;
            }
            if let Err(e) = self.repair(&r) {
                // Rien d'exploitable (arrêt avant la première trame) : on l'écarte sans l'effacer.
                eprintln!("réparation de {} impossible : {e:#}", r.id);
                store.set_status(&r.id, "broken")?;
            }
        }
        let mut out = Vec::new();
        for status in ["processing", "error", "refine"] {
            for r in store.with_status(status)? {
                if busy.contains(&r.id) || r.deleted_ms.is_some() {
                    continue;
                }
                if store.sidecar(&r.id).exists() {
                    let refine = status == "refine";
                    out.push(Pending { id: r.id, language: r.language, diarize: r.diarize, refine });
                } else {
                    store.set_status(&r.id, "ready")?;
                }
            }
        }
        Ok(out)
    }

    fn repair(&self, r: &Recording) -> Result<()> {
        let store = &self.0.store;
        let format = Format::parse(&r.format)?;
        let path = store.path(&r.file);
        let (mut ms, mut peaks) = (0, PeakMeter::new(MODEL_RATE));
        if format == Format::Wav {
            repair_wav(&path)?;
        }
        if r.transcribe {
            let mut side = File::open(store.sidecar(&r.id))?;
            let total = side.metadata()?.len() / 2;
            ms = total / PER_MS;
            let mut at = 0;
            while at < total {
                let n = (total - at).min(1 << 20) as usize;
                peaks.push(&read_i16(&mut side, at, n)?);
                at += n as u64;
            }
        } else if format == Format::Wav {
            let (rate, pcm) = magneto_core::audio::read_wav(&path)?;
            ms = pcm.len() as u64 * 1000 / u64::from(rate);
            peaks = PeakMeter::new(rate);
            peaks.push(&pcm);
        } else {
            let probe = store.path(&format!("{}.probe", r.id));
            ms = m4a::from_adts(&path, &probe)?.max(ms);
            std::fs::remove_file(probe)?;
        }
        let marks = store.detail(&r.id)?.marks;
        self.finalize(r, format, ms, &peaks.peaks, &marks, if r.transcribe { "processing" } else { "ready" })
    }

    /// Reprend la transcription d'un enregistrement déjà arrêté.
    pub fn process(&self, id: &str) -> Result<()> {
        if lock(&self.0.jobs).iter().any(|j| j.id == id) {
            return Ok(());
        }
        let r = self.0.store.recording(id)?;
        let samples = std::fs::metadata(self.0.store.sidecar(id)).context("copie de travail absente")?.len() / 2;
        self.0.models.clear_error();
        self.spawn(Job::new(&r, samples, true, false))
    }

    /// Active la seconde passe pour les transcriptions à venir.
    pub fn set_two_passes(&self, on: bool) {
        self.0.two_passes.store(on, Ordering::Relaxed);
    }

    /// Charge le modèle précis. Il est gros : si rien ne tourne, on rend d'abord
    /// la mémoire des modèles du direct.
    pub fn load_precise(&self, dir: &Path) -> Result<()> {
        if lock(&self.0.jobs).is_empty() && !self.recording_now() {
            self.0.models.release();
        }
        self.0.models.load_precise(dir)
    }

    fn recording_now(&self) -> bool {
        self.session().is_ok_and(|s| lock(&s.mic).state.stage() == 1)
    }

    /// Seconde passe. Le modèle précis doit être chargé ([`Models::load_precise`]).
    pub fn refine(&self, id: &str) -> Result<()> {
        if lock(&self.0.jobs).iter().any(|j| j.id == id) {
            return Ok(());
        }
        let r = self.0.store.recording(id)?;
        ensure!(r.status == "refine", "aucune seconde passe en attente");
        ensure!(self.0.models.precise().is_some(), "le modèle précis n'est pas chargé");
        let samples = std::fs::metadata(self.0.store.sidecar(id)).context("copie de travail absente")?.len() / 2;
        self.spawn(Job::new(&r, samples, true, true))
    }

    fn spawn(&self, job: Arc<Job>) -> Result<()> {
        lock(&self.0.jobs).push(job.clone());
        let engine = self.clone();
        let run = job.clone();
        let started = thread::Builder::new().name("transcription".into()).spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if run.refine { engine.run_precise(&run) } else { engine.run(&run) }
            }))
                .unwrap_or_else(|_| Err(anyhow::anyhow!("la transcription s'est arrêtée brutalement")));
            let mut live = lock(&run.live);
            live.partial.clear();
            live.finished = true;
            if let Err(e) = result {
                live.error = Some(format!("{e:#}"));
                // La copie de travail est gardée : un nouvel essai est possible.
                let done = lock(&run.written).1;
                // Une seconde passe ratée laisse l'enregistrement en attente, avec son premier texte.
                if done && !run.refine {
                    let _ = engine.0.store.set_status(&run.id, "error");
                }
            }
            drop(live);
            lock(&engine.0.jobs).retain(|j| j.id != run.id);
        });
        if let Err(e) = started {
            lock(&self.0.jobs).retain(|j| j.id != job.id);
            return Err(e.into());
        }
        Ok(())
    }

    fn run(&self, job: &Job) -> Result<()> {
        let store = &self.0.store;
        let (asr, voices) = self.0.models.wait(&job.language, job.diarize, || false)?;
        let mut file = File::open(store.sidecar(&job.id))?;
        let mut transcriber = Transcriber::new(asr);
        let mut clusters = Clusters::new(SAME_VOICE_SHORT);
        let mut words: Vec<Word> = Vec::new();
        let mut spans: Vec<Span> = Vec::new();
        let mut read = 0u64;

        let mut keep = |phrases: Vec<Phrase>, read: u64| -> Result<()> {
            for phrase in phrases {
                let (Some(first), Some(last)) = (phrase.words.first(), phrase.words.last()) else { continue };
                let (start_ms, end_ms) = (first.start_ms, last.end_ms);
                let speaker = match &voices {
                    None => 0,
                    Some(v) => {
                        let from = (start_ms * PER_MS).min(read);
                        let to = (end_ms * PER_MS).min(read);
                        let mut side = File::open(store.sidecar(&job.id))?;
                        let sound = to_f32(&read_i16(&mut side, from, (to - from) as usize)?);
                        clusters.place(v.embed(&sound), &[])
                    }
                };
                spans.push(Span { speaker, start_ms, end_ms });
                let text = phrase.words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
                lock(&job.live).lines.push(Line { speaker, start_ms, text });
                append(&mut words, phrase);
            }
            Ok(())
        };

        loop {
            let (written, done) = job.wait(read);
            if read == written && done {
                break;
            }
            let n = ((written - read) as usize).min(BLOCK);
            let samples = to_f32(&read_i16(&mut file, read, n)?);
            read += n as u64;
            keep(transcriber.push(&samples), read)?;
            let partial = transcriber.partial();
            let mut live = lock(&job.live);
            live.read = read;
            live.partial = partial;
        }
        keep(transcriber.finish(), read)?;
        lock(&job.live).partial.clear();

        // Le texte est lisible tout de suite, avec les voix estimées en direct.
        store.replace_turns(&job.id, &turns(words.clone(), &spans))?;
        if let (Some(v), false) = (&voices, words.is_empty()) {
            lock(&job.live).voices = Some(0.0);
            let precise = v.spans(
                read as usize,
                |from, len| Ok(to_f32(&read_i16(&mut file, from as u64, len)?)),
                |p| lock(&job.live).voices = Some(p),
            )?;
            if !precise.is_empty() {
                store.replace_turns(&job.id, &turns(words, &precise))?;
            }
        }
        if self.0.two_passes.load(Ordering::Relaxed) {
            // La copie 16 kHz est gardée pour la seconde passe.
            store.set_status(&job.id, "refine")?;
        } else {
            store.set_status(&job.id, "ready")?;
            std::fs::remove_file(store.sidecar(&job.id))?;
        }
        Ok(())
    }

    /// Relit tout le son avec le modèle précis, puis remplace le texte d'un coup.
    fn run_precise(&self, job: &Job) -> Result<()> {
        let store = &self.0.store;
        let recognizer = self.0.models.precise().context("le modèle précis n'est pas chargé")?;
        let mut file = File::open(store.sidecar(&job.id))?;
        let total = lock(&job.written).0;
        lock(&job.live).precise = Some(0.0);
        let mut words: Vec<Word> = Vec::new();
        let mut at = 0u64;
        while at < total {
            // La dictée en cours, pause comprise, passe d'abord.
            while self.recording_now() {
                thread::sleep(std::time::Duration::from_millis(500));
            }
            // Un échantillon de plus que le maximum dit à `next_cut` qu'il faut couper.
            let n = ((total - at) as usize).min(MAX_SEGMENT + 1);
            let sound = read_i16(&mut file, at, n)?;
            let cut = next_cut(&sound);
            let phrase = precise::transcribe(&recognizer, &to_f32(&sound[..cut]), at / PER_MS)?;
            append(&mut words, phrase);
            at += cut as u64;
            lock(&job.live).precise = Some(at as f32 / total as f32);
        }
        // Les voix trouvées à la première passe sont gardées, avec leurs numéros.
        let spans: Vec<Span> = store.detail(&job.id)?.turns.iter()
            .map(|t| Span { speaker: t.turn.speaker, start_ms: t.turn.start_ms, end_ms: t.turn.end_ms })
            .collect();
        // Un modèle qui ne rend rien n'efface pas un texte existant.
        if !words.is_empty() {
            store.replace_turns(&job.id, &turns_keeping(words, &spans))?;
        }
        store.set_status(&job.id, "ready")?;
        std::fs::remove_file(store.sidecar(&job.id))?;
        Ok(())
    }

    /// Libère la mémoire si rien n'utilise les modèles.
    pub fn release_models(&self) -> bool {
        let idle = lock(&self.0.jobs).is_empty();
        if idle {
            self.0.models.release();
        }
        idle
    }

    /// Point d'entrée d'un futur analyseur local (voir `magneto_core::analysis`).
    pub fn register_analyzer(&self, a: Arc<dyn analysis::Analyzer>) {
        lock(&self.0.analyzers).register(a);
    }
    pub fn analyzers(&self) -> Vec<(String, String)> {
        lock(&self.0.analyzers).list()
    }
    pub fn analyze(&self, id: &str, analyzer: &str, now_ms: i64) -> Result<Analysis> {
        let registry = lock(&self.0.analyzers).clone();
        let a = registry.get(analyzer).context("analyseur non installé")?;
        self.0.cancel_analysis.store(false, Ordering::Relaxed);
        let detail = self.0.store.detail(id)?;
        let out = analysis::run(a.as_ref(), &detail, &self.0.cancel_analysis, |_| {})?;
        self.0.store.save_analysis(id, now_ms, &out)?;
        Ok(out)
    }
    pub fn cancel_analysis(&self) {
        self.0.cancel_analysis.store(true, Ordering::Relaxed);
    }
}

fn read_i16(file: &mut File, from: u64, n: usize) -> Result<Vec<i16>> {
    file.seek(SeekFrom::Start(from * 2))?;
    let mut bytes = vec![0u8; n * 2];
    file.read_exact(&mut bytes)?;
    Ok(bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect())
}

fn to_f32(pcm: &[i16]) -> Vec<f32> {
    pcm.iter().map(|&s| f32::from(s) / 32768.0).collect()
}
