extern "C" {
    fn mix(a: i32) -> i32;
}

#[no_mangle]
pub extern "C" fn fold(n: i32) -> i32 {
    crate::logic::fold(n, |a| unsafe { mix(a) })
}
