#[no_mangle]
pub extern "C" fn twist(a: i32) -> i32 {
    crate::logic::twist(a)
}
