pub fn mix(a: i32) -> i32 {
    (a as u32).wrapping_mul(31).wrapping_add(7) as i32
}
