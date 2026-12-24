//! Ouvre les fichiers `.data` de Kroko : un en-tête JSON puis quatre blocs
//! précédés de leur longueur (u32 petit-boutiste).

use crate::asr::MODEL_FILES;
use anyhow::{bail, ensure, Context, Result};
use std::path::Path;

fn take<'a>(data: &mut &'a [u8]) -> Result<&'a [u8]> {
    let (len, rest) = data.split_first_chunk::<4>().context("fichier Kroko tronqué")?;
    let len = u32::from_le_bytes(*len) as usize;
    ensure!(rest.len() >= len, "fichier Kroko tronqué");
    let (block, rest) = rest.split_at(len);
    *data = rest;
    Ok(block)
}

/// Écrit les quatre fichiers du modèle dans `out`. Rend l'en-tête.
pub fn unpack(data: &[u8], out: &Path) -> Result<serde_json::Value> {
    let mut rest = data;
    let header: serde_json::Value =
        serde_json::from_slice(take(&mut rest)?).context("en-tête Kroko illisible")?;
    if header.get("free") == Some(&serde_json::Value::Bool(false)) {
        bail!("ce modèle Kroko est commercial et chiffré");
    }
    let blocks = MODEL_FILES.iter().map(|_| take(&mut rest)).collect::<Result<Vec<_>>>()?;
    ensure!(rest.is_empty(), "données en trop à la fin du fichier Kroko");
    ensure!(blocks[3].starts_with(b"<blk> 0"), "la table des mots n'est pas celle attendue");
    std::fs::create_dir_all(out)?;
    for (name, block) in MODEL_FILES.iter().zip(blocks) {
        std::fs::write(out.join(name), block)?;
    }
    Ok(header)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack(header: &str, blocks: &[&[u8]]) -> Vec<u8> {
        let mut out = Vec::new();
        for b in std::iter::once(header.as_bytes()).chain(blocks.iter().copied()) {
            out.extend((b.len() as u32).to_le_bytes());
            out.extend(b);
        }
        out
    }

    #[test]
    fn unpacks_and_refuses_bad_files() {
        let dir = tempfile::tempdir().unwrap();
        let good = pack(r#"{"type":"zipformer2","free":true}"#, &[b"E", b"D", b"J", b"<blk> 0\n"]);
        assert_eq!(unpack(&good, dir.path()).unwrap()["type"], "zipformer2");
        assert_eq!(std::fs::read(dir.path().join("joiner.onnx")).unwrap(), b"J");
        for n in 0..good.len() {
            assert!(unpack(&good[..n], dir.path()).is_err(), "coupé à {n}");
        }
        assert!(unpack(&pack(r#"{"free":false}"#, &[b"E", b"D", b"J", b"<blk> 0"]), dir.path()).is_err());
    }
}
