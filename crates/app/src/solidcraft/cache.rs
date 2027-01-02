//! Best-effort, bounded cache for successful saved-model viewport evaluations.
use std::{
    env, fs,
    io::{Read, Write},
    path::PathBuf,
    sync::{OnceLock, mpsc},
    thread,
    time::UNIX_EPOCH,
};

use scadence_viewport::Mesh;
use sha2::{Digest, Sha256};

use super::native::Evaluation;

// Eight fixed slots bound disk use without a directory scan or a cache index.
const SLOTS: u8 = 8;
const MAX_BYTES: usize = 24 * 1024 * 1024;
const MAX_TRIANGLES: usize = 200_000;

pub(super) struct Entry {
    path: PathBuf,
    key: [u8; 32],
}

impl Entry {
    pub(super) fn for_source(source: &str) -> Option<Self> {
        static BUILD: OnceLock<Option<[u8; 32]>> = OnceLock::new();
        let build = BUILD
            .get_or_init(|| {
                let exe = fs::metadata(env::current_exe().ok()?).ok()?;
                let modified = exe.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
                let mut hash = Sha256::new();
                // Include the locked engine revision and distinguish local rebuilds with the same version.
                hash.update(include_bytes!("../../../../Cargo.lock"));
                hash.update(exe.len().to_le_bytes());
                hash.update(modified.as_nanos().to_le_bytes());
                Some(hash.finalize().into())
            })
            .as_ref()?;
        let mut hash = Sha256::new();
        hash.update(b"scadence-solidcraft-viewport-v1");
        hash.update(build);
        hash.update(source.as_bytes());
        let key = hash.finalize().into();
        let dir = env::var_os("XDG_CACHE_HOME")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                if cfg!(target_os = "windows") {
                    env::var_os("LOCALAPPDATA").map(PathBuf::from)
                } else {
                    let home = PathBuf::from(env::var_os("HOME")?);
                    Some(home.join(if cfg!(target_os = "macos") {
                        "Library/Caches"
                    } else {
                        ".cache"
                    }))
                }
            })?;
        Some(Self::at(dir.join("scadence/solidcraft-viewport"), key))
    }

    fn at(dir: PathBuf, key: [u8; 32]) -> Self {
        Self {
            path: dir.join(format!("slot-{}.bin", key[0] % SLOTS)),
            key,
        }
    }

    pub(super) fn load(&self, ids: &[&str]) -> Option<Evaluation> {
        let mut file = fs::File::open(&self.path).ok()?;
        let mut header = [0; 64];
        file.read_exact(&mut header).ok()?;
        if header[..32] != self.key {
            return None;
        }
        let mut bytes = Vec::new();
        file.take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() > MAX_BYTES || Sha256::digest(&bytes)[..] != header[32..] {
            return None;
        }
        let preview: Evaluation = serde_json::from_slice(&bytes).ok()?;
        let unique: std::collections::BTreeSet<_> =
            preview.bodies.iter().map(|(id, _)| id.as_str()).collect();
        if unique.len() != preview.bodies.len()
            || preview.faces.len() != unique.len()
            || !preview.bodies.iter().all(|(id, mesh)| {
                ids.contains(&id.as_str())
                    && valid(mesh)
                    && preview.faces.get(id).is_some_and(|faces| {
                        faces.len() == mesh.triangle_count()
                            && faces.iter().all(|name| !name.is_empty())
                    })
            })
            || !preview.treatments.iter().all(|view| {
                ids.contains(&view.body.as_str()) && valid(&view.before) && valid(&view.after)
            })
        {
            return None;
        }
        Some(preview)
    }

    pub(super) fn store(self, preview: &Evaluation) {
        // shortcut: skip oversized entries until the cache has a compact mesh format.
        let triangles = preview
            .bodies
            .iter()
            .map(|(_, mesh)| mesh.triangle_count())
            .chain(
                preview
                    .treatments
                    .iter()
                    .map(|view| view.before.triangle_count() + view.after.triangle_count()),
            )
            .sum::<usize>();
        if triangles > MAX_TRIANGLES {
            return;
        }
        type Job = (Entry, Evaluation);
        static WRITER: OnceLock<Option<mpsc::SyncSender<Job>>> = OnceLock::new();
        if let Some(writer) = WRITER.get_or_init(|| {
            let (send, receive) = mpsc::sync_channel::<Job>(1);
            thread::Builder::new()
                .name("solidcraft-preview-cache".into())
                .spawn(move || {
                    while let Ok((entry, preview)) = receive.recv() {
                        let _ = entry.write(&preview);
                    }
                })
                .ok()?;
            Some(send)
        }) {
            let _ = writer.try_send((self, preview.clone()));
        }
    }

    fn write(&self, preview: &Evaluation) -> Option<()> {
        let bytes = serde_json::to_vec(preview).ok()?;
        if bytes.len() > MAX_BYTES {
            return None;
        }
        let dir = self.path.parent()?;
        fs::create_dir_all(dir).ok()?;
        let mut staged = tempfile::NamedTempFile::new_in(dir).ok()?;
        staged.write_all(&self.key).ok()?;
        staged.write_all(&Sha256::digest(&bytes)).ok()?;
        staged.write_all(&bytes).ok()?;
        staged.persist(&self.path).ok()?;
        Some(())
    }
}

fn valid(mesh: &Mesh) -> bool {
    let n = mesh.positions.len();
    !mesh.indices.is_empty()
        && mesh.indices.len().is_multiple_of(3)
        && mesh.triangle_count() <= MAX_TRIANGLES
        && mesh.normals.len() == n
        && mesh
            .positions
            .iter()
            .chain(&mesh.normals)
            .flatten()
            .all(|x| x.is_finite())
        && mesh.indices.iter().all(|&index| (index as usize) < n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solidcraft::PreviewEngine;

    #[test]
    fn reopens_a_valid_entry_and_rejects_stale_or_corrupt_data() {
        let dir = tempfile::tempdir().unwrap();
        let key = [1; 32];
        let entry = Entry::at(dir.path().into(), key);
        let mesh = Mesh::from_triangles(&[[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]], &[[0, 1, 2]])
            .unwrap();
        let preview = Evaluation {
            bodies: vec![("body".into(), mesh)],
            faces: [("body".into(), vec!["Top".into()])].into(),
            engine: PreviewEngine::InProcess { warm: false },
            overlaps: Vec::new(),
            treatments: Vec::new(),
        };
        entry.write(&preview).unwrap();
        assert_eq!(entry.load(&["body"]).unwrap().bodies, preview.bodies);
        assert!(entry.load(&["wrong"]).is_none());
        let stale = Entry {
            path: entry.path.clone(),
            key: [2; 32],
        };
        assert!(stale.load(&["body"]).is_none());
        let mut file = fs::OpenOptions::new()
            .append(true)
            .open(&entry.path)
            .unwrap();
        file.write_all(b"bad").unwrap();
        assert!(entry.load(&["body"]).is_none());
    }
}
