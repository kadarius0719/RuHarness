//! Content hashing (docs/SCHEMAS.md "Hashes"): blake3, rendered as
//! `blake3:<64-hex>`; file-set hashes over sorted (path, file-hash) pairs.
//! Nothing is ever keyed by a commit SHA.

use crate::error::Error;
use std::path::Path;

/// Prefix carried by every rendered hash.
pub const HASH_PREFIX: &str = "blake3:";

/// Hash raw bytes, rendered as `blake3:<64-hex>`.
pub fn bytes_hash(bytes: &[u8]) -> String {
    format!("{HASH_PREFIX}{}", blake3::hash(bytes).to_hex())
}

/// Hash a file's contents, rendered as `blake3:<64-hex>`. Read by
/// streaming, so a file of any size is hashed in bounded memory (the
/// project map hashes files over its read cap, docs/PROJECT-MAP-DESIGN.md
/// §3.1 step 1).
pub fn file_hash(path: &Path) -> Result<String, Error> {
    let mut file = std::fs::File::open(path).map_err(|e| Error::io(path, e))?;
    let mut hasher = blake3::Hasher::new();
    std::io::copy(&mut file, &mut hasher).map_err(|e| Error::io(path, e))?;
    Ok(format!("{HASH_PREFIX}{}", hasher.finalize().to_hex()))
}

/// Hash everything `reader` yields, streamed in bounded memory, rendered as
/// `blake3:<64-hex>`, with the number of bytes read (a caller with a byte
/// budget reads through `Read::take`).
pub fn reader_hash<R: std::io::Read>(reader: &mut R) -> std::io::Result<(String, u64)> {
    let mut hasher = blake3::Hasher::new();
    let read = std::io::copy(reader, &mut hasher)?;
    Ok((format!("{HASH_PREFIX}{}", hasher.finalize().to_hex()), read))
}

/// File-set hash: for the given (repo-relative path, per-file rendered hash)
/// pairs, sorted by path, hash the concatenation of `<path>\0<hex>\n` where
/// `<hex>` is the per-file hash with its `blake3:` prefix stripped.
pub fn file_set_hash(pairs: &[(String, String)]) -> String {
    let mut sorted: Vec<&(String, String)> = pairs.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut hasher = blake3::Hasher::new();
    for (path, hash) in sorted {
        hasher.update(path.as_bytes());
        hasher.update(b"\0");
        hasher.update(hash.strip_prefix(HASH_PREFIX).unwrap_or(hash).as_bytes());
        hasher.update(b"\n");
    }
    format!("{HASH_PREFIX}{}", hasher.finalize().to_hex())
}

/// Compute the file-set hash of concrete files on disk. `paths` are
/// repo-relative; they are read relative to `root`.
pub fn file_set_hash_on_disk(root: &Path, paths: &[String]) -> Result<String, Error> {
    let mut pairs = Vec::with_capacity(paths.len());
    for p in paths {
        pairs.push((p.clone(), file_hash(&root.join(p))?));
    }
    Ok(file_set_hash(&pairs))
}

/// The `rust_crate` verdict digest (docs/SCHEMAS.md "Verdicts"): a file-set
/// hash over exactly `Cargo.toml`, `Cargo.lock` (when present), and every
/// non-dotfile under `src/` of the unit crate at `crate_dir`, paths
/// repo-relative to `root`. A closed file list: nothing else in the crate
/// directory affects the digest, so independent implementations can
/// reproduce committed digests and stray files cannot flip freshness.
pub fn unit_crate_file_set_hash(root: &Path, crate_dir: &Path) -> Result<String, Error> {
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    for name in ["Cargo.toml", "Cargo.lock"] {
        let p = crate_dir.join(name);
        if p.exists() {
            files.push(p);
        }
    }
    let src = crate_dir.join("src");
    if src.exists() {
        collect_files(&src, &mut files)?;
    }
    files.sort();
    let mut pairs = Vec::with_capacity(files.len());
    for f in &files {
        let rel = f
            .strip_prefix(root)
            .map_err(|_| {
                Error::Invariant(format!("{} escapes root {}", f.display(), root.display()))
            })?
            .to_string_lossy()
            .into_owned();
        pairs.push((rel, file_hash(f)?));
    }
    Ok(file_set_hash(&pairs))
}

/// Location-independent crate content hash (docs/SCHEMAS.md attempts
/// ledger): the same closed file list as [`unit_crate_file_set_hash`], but
/// with paths relative to the crate dir — so a candidate's digest still
/// matches after promotion moves it.
pub fn crate_content_hash(crate_dir: &Path) -> Result<String, Error> {
    unit_crate_file_set_hash(crate_dir, crate_dir)
}

/// [`crate_content_hash`] without the files named in `skip` (crate-relative,
/// `/`-separated, such as `Cargo.toml` or `src/main.rs`): for a crate whose
/// harness-owned files depend on where it stands (the program crate,
/// [`crate::program::candidate_digest`]), so its digest still matches after
/// promotion moves it. With `skip` empty this IS [`crate_content_hash`].
pub fn crate_content_hash_without(crate_dir: &Path, skip: &[&str]) -> Result<String, Error> {
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    for name in ["Cargo.toml", "Cargo.lock"] {
        let p = crate_dir.join(name);
        if p.exists() {
            files.push(p);
        }
    }
    let src = crate_dir.join("src");
    if src.exists() {
        collect_files(&src, &mut files)?;
    }
    files.sort();
    let mut pairs = Vec::with_capacity(files.len());
    for f in &files {
        let rel = f
            .strip_prefix(crate_dir)
            .map_err(|_| {
                Error::Invariant(format!(
                    "{} escapes root {}",
                    f.display(),
                    crate_dir.display()
                ))
            })?
            .to_string_lossy()
            .into_owned();
        if skip.contains(&rel.as_str()) {
            continue;
        }
        pairs.push((rel, file_hash(f)?));
    }
    Ok(file_set_hash(&pairs))
}

fn collect_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) -> Result<(), Error> {
    let entries = std::fs::read_dir(dir).map_err(|e| Error::io(dir, e))?;
    for entry in entries {
        let entry = entry.map_err(|e| Error::io(dir, e))?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue; // dotfiles (e.g. .DS_Store) never affect digests
        }
        if path.is_dir() {
            collect_files(&path, out)?;
        } else {
            out.push(path);
        }
    }
    Ok(())
}

/// `bytes` random bytes as lowercase hex, for unpredictable temp names:
/// from `/dev/urandom`, else (no such device) blake3 over the time, the pid
/// and a process-wide counter — unpredictable enough for a name, never a
/// secret.
pub fn random_hex(bytes: usize) -> String {
    use std::io::Read;
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut buf = vec![0u8; bytes];
    let read = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut buf));
    if read.is_err() {
        let mut hasher = blake3::Hasher::new();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        hasher.update(&now.to_le_bytes());
        hasher.update(&std::process::id().to_le_bytes());
        hasher.update(&COUNTER.fetch_add(1, Ordering::Relaxed).to_le_bytes());
        let digest = hasher.finalize();
        for (i, b) in buf.iter_mut().enumerate() {
            *b = digest.as_bytes()[i % 32];
        }
    }
    buf.iter().map(|b| format!("{b:02x}")).collect()
}
