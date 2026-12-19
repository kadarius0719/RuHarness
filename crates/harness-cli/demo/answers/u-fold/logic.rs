pub fn fold(n: i32, mix: impl Fn(i32) -> i32) -> i32 {
    let mut s: u32 = 0;
    let mut i = 0;
    while i < n {
        s = s.wrapping_add((mix(i) as u32) ^ (i as u32));
        i += 1;
    }
    (s % 100000) as i32
}
