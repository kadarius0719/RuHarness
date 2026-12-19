//! The program's safe part.
/// How many bytes the file at `path` holds; `None` when it cannot be read.
pub fn count_bytes(path: &std::ffi::OsStr) -> Option<i32> {
    std::fs::read(path).ok().map(|bytes| bytes.len() as i32)
}
