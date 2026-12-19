use std::ffi::{c_char, c_int, CStr, OsStr};
use std::io::Write;
use std::os::unix::ffi::OsStrExt;

extern "C" {
    fn fold(n: c_int) -> c_int;
    fn twist(a: c_int) -> c_int;
}

/// The program's start, as the C's.
#[no_mangle]
pub unsafe extern "C" fn main(argc: c_int, argv: *mut *mut c_char) -> c_int {
    if argc <= 2 {
        return 2;
    }
    let path = CStr::from_ptr(*argv.add(2));
    let Some(count) = crate::logic::count_bytes(OsStr::from_bytes(path.to_bytes())) else {
        return 2;
    };
    let line = format!("{} {}\n", fold(count % 50), twist(count));
    let mut out = std::io::stdout().lock();
    if out.write_all(line.as_bytes()).and_then(|()| out.flush()).is_err() {
        return 1;
    }
    0
}
