#[no_mangle]
pub extern "C" fn mix(a: i32) -> i32 {
    crate::logic::mix(a)
}
