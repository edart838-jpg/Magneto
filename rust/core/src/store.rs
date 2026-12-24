//! Bibliothèque locale : une base SQLite dans le stockage privé de l'app.

use crate::analysis::Analysis;
use crate::fusion::{Turn, Word};
use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// Durée de conservation dans « Récemment supprimés ».
pub const TRASH_DAYS: i64 = 30;

const SCHEMA: &str = "
CREATE TABLE recordings(
  id TEXT PRIMARY KEY, title TEXT NOT NULL, created_ms INTEGER NOT NULL,
  duration_ms INTEGER NOT NULL DEFAULT 0, file TEXT NOT NULL, format TEXT NOT NULL,
  language TEXT NOT NULL, transcribe INTEGER NOT NULL, diarize INTEGER NOT NULL,
  status TEXT NOT NULL, size INTEGER NOT NULL DEFAULT 0, deleted_ms INTEGER,
  peaks BLOB NOT NULL DEFAULT x'', marks TEXT NOT NULL DEFAULT '[]');
CREATE TABLE turns(
  id INTEGER PRIMARY KEY, recording TEXT NOT NULL REFERENCES recordings(id) ON DELETE CASCADE,
  speaker INTEGER NOT NULL, start_ms INTEGER NOT NULL, end_ms INTEGER NOT NULL,
  text TEXT NOT NULL, words TEXT NOT NULL);
CREATE INDEX turns_by_recording ON turns(recording, start_ms);
CREATE TABLE speakers(
  recording TEXT NOT NULL REFERENCES recordings(id) ON DELETE CASCADE,
  speaker INTEGER NOT NULL, name TEXT NOT NULL, PRIMARY KEY(recording, speaker));
CREATE TABLE analyses(
  recording TEXT NOT NULL REFERENCES recordings(id) ON DELETE CASCADE,
  analyzer TEXT NOT NULL, created_ms INTEGER NOT NULL, content TEXT NOT NULL,
  PRIMARY KEY(recording, analyzer));
CREATE VIRTUAL TABLE turns_fts USING fts5(
  text, content='turns', content_rowid='id', tokenize='unicode61 remove_diacritics 2');
CREATE TRIGGER turns_added AFTER INSERT ON turns BEGIN
  INSERT INTO turns_fts(rowid, text) VALUES (new.id, new.text); END;
CREATE TRIGGER turns_removed AFTER DELETE ON turns BEGIN
  INSERT INTO turns_fts(turns_fts, rowid, text) VALUES ('delete', old.id, old.text); END;
PRAGMA user_version = 1;";

/// États enregistrés : `recording` (en cours ou interrompu), `processing`,
/// `refine` (seconde passe en attente), `error`, `broken`, `ready`.
#[derive(Clone, Debug, Serialize)]
pub struct Recording {
    pub id: String,
    pub title: String,
    pub created_ms: i64,
    pub duration_ms: i64,
    pub file: String,
    pub format: String,
    pub language: String,
    pub transcribe: bool,
    pub diarize: bool,
    pub status: String,
    pub size: i64,
    pub deleted_ms: Option<i64>,
    pub voices: i64,
    pub preview: String,
}

#[derive(Serialize)]
pub struct SavedTurn {
    #[serde(flatten)]
    pub turn: Turn,
    pub text: String,
}

#[derive(Serialize)]
pub struct Detail {
    #[serde(flatten)]
    pub recording: Recording,
    pub turns: Vec<SavedTurn>,
    /// Nom affiché de chaque voix, dans l'ordre de leur numéro.
    pub speakers: Vec<String>,
    pub peaks: Vec<u8>,
    pub marks: Vec<u64>,
    pub analyses: Vec<Analysis>,
}

pub struct Store {
    db: Mutex<Connection>,
    pub audio_dir: PathBuf,
}

const COLUMNS: &str = "r.id, r.title, r.created_ms, r.duration_ms, r.file, r.format, r.language,
  r.transcribe, r.diarize, r.status, r.size, r.deleted_ms,
  (SELECT count(DISTINCT speaker) FROM turns WHERE recording = r.id)";

fn recording(row: &Row) -> rusqlite::Result<Recording> {
    Ok(Recording {
        id: row.get(0)?, title: row.get(1)?, created_ms: row.get(2)?, duration_ms: row.get(3)?,
        file: row.get(4)?, format: row.get(5)?, language: row.get(6)?, transcribe: row.get(7)?,
        diarize: row.get(8)?, status: row.get(9)?, size: row.get(10)?, deleted_ms: row.get(11)?,
        voices: row.get(12)?, preview: row.get::<_, Option<String>>(13)?.unwrap_or_default(),
    })
}

impl Store {
    pub fn open(dir: &Path) -> Result<Self> {
        let audio_dir = dir.join("audio");
        std::fs::create_dir_all(&audio_dir)?;
        let db = Connection::open(dir.join("magneto.db")).context("ouverture de la base")?;
        db.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; PRAGMA secure_delete = ON;")?;
        match db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? {
            0 => db.execute_batch(&format!("BEGIN; {SCHEMA} COMMIT;"))?,
            1 => {}
            v => bail!("base créée par une version plus récente ({v})"),
        }
        Ok(Self { db: Mutex::new(db), audio_dir })
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn path(&self, file: &str) -> PathBuf {
        self.audio_dir.join(file)
    }

    /// Copie 16 kHz utilisée par l'IA, effacée dès la transcription finie.
    pub fn sidecar(&self, id: &str) -> PathBuf {
        self.audio_dir.join(format!("{id}.pcm16k"))
    }

    pub fn create(&self, r: &Recording) -> Result<()> {
        self.db().execute(
            "INSERT INTO recordings(id,title,created_ms,file,format,language,transcribe,diarize,status)
             VALUES (?,?,?,?,?,?,?,?,'recording')",
            params![r.id, r.title, r.created_ms, r.file, r.format, r.language, r.transcribe, r.diarize],
        )?;
        Ok(())
    }

    pub fn audio_saved(&self, id: &str, file: &str, duration_ms: u64, peaks: &[u8], marks: &[u64], status: &str) -> Result<()> {
        let size = std::fs::metadata(self.path(file))?.len();
        self.db().execute(
            "UPDATE recordings SET file=?, duration_ms=?, peaks=?, marks=?, status=?, size=? WHERE id=?",
            params![file, duration_ms as i64, peaks, serde_json::to_string(marks)?, status, size as i64, id],
        )?;
        Ok(())
    }

    pub fn set_marks(&self, id: &str, marks: &[u64]) -> Result<()> {
        self.db().execute("UPDATE recordings SET marks=? WHERE id=?", params![serde_json::to_string(marks)?, id])?;
        Ok(())
    }

    pub fn set_status(&self, id: &str, status: &str) -> Result<()> {
        self.db().execute("UPDATE recordings SET status=? WHERE id=?", params![status, id])?;
        Ok(())
    }

    /// Remplace tout le texte d'un coup : on ne voit jamais un texte à moitié mis à jour.
    pub fn replace_turns(&self, id: &str, turns: &[Turn]) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        tx.execute("DELETE FROM turns WHERE recording=?", [id])?;
        {
            let mut add = tx.prepare(
                "INSERT INTO turns(recording,speaker,start_ms,end_ms,text,words) VALUES (?,?,?,?,?,?)")?;
            for t in turns {
                add.execute(params![id, t.speaker, t.start_ms as i64, t.end_ms as i64, t.text(),
                    serde_json::to_string(&t.words)?])?;
            }
        }
        Ok(tx.commit()?)
    }

    pub fn list(&self, query: &str, trash: bool) -> Result<Vec<Recording>> {
        let db = self.db();
        let fts = fts_query(query);
        let preview = if fts.is_some() {
            "coalesce((SELECT snippet(turns_fts, 0, '', '', '…', 12) FROM turns_fts JOIN turns t ON t.id = turns_fts.rowid
               WHERE turns_fts MATCH ?2 AND t.recording = r.id ORDER BY rank LIMIT 1),
              (SELECT substr(text,1,120) FROM turns WHERE recording = r.id ORDER BY start_ms LIMIT 1))"
        } else {
            "(SELECT substr(text,1,120) FROM turns WHERE recording = r.id AND ?2 IS NULL ORDER BY start_ms LIMIT 1)"
        };
        let filter = if fts.is_some() {
            "AND (r.id IN (SELECT t.recording FROM turns_fts JOIN turns t ON t.id = turns_fts.rowid WHERE turns_fts MATCH ?2)
              OR instr(lower(r.title), lower(?3)) > 0)"
        } else {
            "AND ?3 IS NOT NULL"
        };
        let sql = format!(
            "SELECT {COLUMNS}, {preview} FROM recordings r
             WHERE (r.deleted_ms IS NOT NULL) = ?1 {filter} ORDER BY r.created_ms DESC");
        let mut stmt = db.prepare(&sql)?;
        let rows = stmt.query_map(params![trash, fts, query.trim()], recording)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn recording(&self, id: &str) -> Result<Recording> {
        self.db()
            .query_row(&format!("SELECT {COLUMNS}, NULL FROM recordings r WHERE r.id=?"), [id], recording)
            .optional()?
            .with_context(|| format!("enregistrement introuvable : {id}"))
    }

    pub fn detail(&self, id: &str) -> Result<Detail> {
        let recording = self.recording(id)?;
        let db = self.db();
        let mut stmt = db.prepare(
            "SELECT speaker,start_ms,end_ms,text,words FROM turns WHERE recording=? ORDER BY start_ms, id")?;
        let turns = stmt
            .query_map([id], |r| {
                let words: Vec<Word> = serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or_default();
                Ok(SavedTurn {
                    turn: Turn { speaker: r.get(0)?, start_ms: r.get::<_, i64>(1)? as u64, end_ms: r.get::<_, i64>(2)? as u64, words },
                    text: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let voices = turns.iter().map(|t| t.turn.speaker + 1).max().unwrap_or(0);
        let mut speakers: Vec<String> = (1..=voices).map(|n| format!("Voix {n}")).collect();
        let mut stmt = db.prepare("SELECT speaker,name FROM speakers WHERE recording=?")?;
        for row in stmt.query_map([id], |r| Ok((r.get::<_, usize>(0)?, r.get::<_, String>(1)?)))? {
            let (n, name) = row?;
            if let Some(slot) = speakers.get_mut(n) {
                *slot = name;
            }
        }
        let (peaks, marks): (Vec<u8>, String) =
            db.query_row("SELECT peaks,marks FROM recordings WHERE id=?", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let mut stmt = db.prepare("SELECT content FROM analyses WHERE recording=? ORDER BY created_ms DESC")?;
        let analyses = stmt
            .query_map([id], |r| r.get::<_, String>(0))?
            .filter_map(|c| serde_json::from_str(&c.ok()?).ok())
            .collect();
        Ok(Detail { recording, turns, speakers, peaks, marks: serde_json::from_str(&marks)?, analyses })
    }

    pub fn rename(&self, id: &str, title: &str) -> Result<()> {
        let title = title.trim();
        if title.is_empty() {
            bail!("le titre est vide");
        }
        self.db().execute("UPDATE recordings SET title=? WHERE id=?", params![title, id])?;
        Ok(())
    }

    pub fn rename_speaker(&self, id: &str, speaker: u32, name: &str) -> Result<()> {
        let name = name.trim();
        let db = self.db();
        if name.is_empty() {
            db.execute("DELETE FROM speakers WHERE recording=? AND speaker=?", params![id, speaker])?;
        } else {
            db.execute("INSERT OR REPLACE INTO speakers VALUES (?,?,?)", params![id, speaker, name])?;
        }
        Ok(())
    }

    pub fn save_analysis(&self, id: &str, now_ms: i64, analysis: &Analysis) -> Result<()> {
        self.db().execute(
            "INSERT OR REPLACE INTO analyses VALUES (?,?,?,?)",
            params![id, analysis.analyzer, now_ms, serde_json::to_string(analysis)?],
        )?;
        Ok(())
    }

    pub fn trash(&self, id: &str, now_ms: i64) -> Result<()> {
        self.db().execute("UPDATE recordings SET deleted_ms=? WHERE id=? AND status<>'recording'", params![now_ms, id])?;
        Ok(())
    }

    pub fn restore(&self, id: &str) -> Result<()> {
        self.db().execute("UPDATE recordings SET deleted_ms=NULL WHERE id=?", [id])?;
        Ok(())
    }

    /// Suppression définitive. Refusée hors de la corbeille.
    pub fn purge(&self, id: &str) -> Result<()> {
        let r = self.recording(id)?;
        if r.deleted_ms.is_none() {
            bail!("seul un élément de la corbeille peut être effacé");
        }
        for path in [self.path(&r.file), self.sidecar(id)] {
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        self.db().execute("DELETE FROM recordings WHERE id=?", [id])?;
        Ok(())
    }

    /// Vide ce qui est dans la corbeille depuis plus de 30 jours.
    pub fn purge_old(&self, now_ms: i64) -> Result<usize> {
        let limit = now_ms - TRASH_DAYS * 86_400_000;
        let old: Vec<_> = self.list("", true)?.into_iter()
            .filter(|r| r.deleted_ms.is_some_and(|d| d < limit)).collect();
        old.iter().try_for_each(|r| self.purge(&r.id))?;
        Ok(old.len())
    }

    pub fn with_status(&self, status: &str) -> Result<Vec<Recording>> {
        let db = self.db();
        let mut stmt = db.prepare(&format!("SELECT {COLUMNS}, NULL FROM recordings r WHERE r.status=? ORDER BY r.created_ms"))?;
        let rows = stmt.query_map([status], recording)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

/// Chaque mot est cité : la saisie ne peut pas être prise pour de la syntaxe FTS.
/// Le dernier mot est un préfixe, pour chercher pendant la frappe.
fn fts_query(input: &str) -> Option<String> {
    let words: Vec<String> = input
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{w}\""))
        .collect();
    (!words.is_empty()).then(|| words.join(" ") + "*")
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn sample(id: &str) -> Recording {
        Recording {
            id: id.into(), title: format!("Réunion {id}"), created_ms: 1, duration_ms: 0,
            file: format!("{id}.wav"), format: "wav".into(), language: "fr".into(), transcribe: true,
            diarize: true, status: String::new(), size: 0, deleted_ms: None, voices: 0, preview: String::new(),
        }
    }
    fn turn(speaker: u32, start: u64, text: &str) -> Turn {
        let words = text.split(' ').map(|t| Word { text: t.into(), start_ms: start, end_ms: start + 1 }).collect();
        Turn { speaker, start_ms: start, end_ms: start + 1, words }
    }
    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(dir.path()).unwrap();
        for id in ["a", "b"] {
            s.create(&sample(id)).unwrap();
            std::fs::write(s.path(&format!("{id}.wav")), b"son").unwrap();
            s.audio_saved(id, &format!("{id}.wav"), 5000, &[1, 2], &[42], "ready").unwrap();
        }
        s.replace_turns("a", &[turn(0, 0, "Le café est prêt"), turn(1, 9, "Merci beaucoup")]).unwrap();
        (dir, s)
    }

    #[test]
    fn search_ignores_accents_and_accepts_prefixes() {
        let (_d, s) = store();
        for q in ["cafe", "CAFÉ", "caf", "prêt café", "merci"] {
            assert_eq!(s.list(q, false).unwrap().len(), 1, "{q}");
        }
        assert_eq!(s.list("réunion b", false).unwrap()[0].id, "b");
        assert_eq!(s.list("", false).unwrap().len(), 2);
        assert!(s.list("introuvable", false).unwrap().is_empty());
    }

    #[test]
    fn hostile_searches_are_just_text() {
        let (_d, s) = store();
        for q in ["\"", "a OR b", "text:*", "'; DROP TABLE turns;--", "NEAR(", "*", "-", "^café"] {
            s.list(q, false).unwrap();
        }
        assert_eq!(s.list("cafe", false).unwrap().len(), 1);
    }

    #[test]
    fn replacing_text_leaves_no_trace_in_search() {
        let (_d, s) = store();
        s.replace_turns("a", &[turn(0, 0, "Autre chose")]).unwrap();
        assert!(s.list("cafe", false).unwrap().is_empty());
        assert_eq!(s.list("autre", false).unwrap()[0].preview, "Autre chose");
    }

    #[test]
    fn detail_has_names_marks_and_peaks() {
        let (_d, s) = store();
        s.rename_speaker("a", 1, "Karim").unwrap();
        let d = s.detail("a").unwrap();
        assert_eq!(d.speakers, ["Voix 1", "Karim"]);
        assert_eq!((d.peaks, d.marks, d.recording.voices), (vec![1, 2], vec![42], 2));
        s.rename_speaker("a", 1, " ").unwrap();
        assert_eq!(s.detail("a").unwrap().speakers[1], "Voix 2");
    }

    #[test]
    fn nothing_is_erased_outside_the_trash() {
        let (_d, s) = store();
        assert!(s.purge("a").is_err());
        s.trash("a", 1000).unwrap();
        assert_eq!((s.list("", false).unwrap().len(), s.list("", true).unwrap().len()), (1, 1));
        s.restore("a").unwrap();
        s.trash("a", 1000).unwrap();
        assert_eq!(s.purge_old(1000 + 29 * 86_400_000).unwrap(), 0);
        assert_eq!(s.purge_old(1001 + 30 * 86_400_000).unwrap(), 1);
        assert!(!s.path("a.wav").exists());
        assert!(s.list("cafe", true).unwrap().is_empty());
    }

    #[test]
    fn reopening_keeps_everything() {
        let (d, s) = store();
        drop(s);
        assert_eq!(Store::open(d.path()).unwrap().list("cafe", false).unwrap().len(), 1);
    }
}
