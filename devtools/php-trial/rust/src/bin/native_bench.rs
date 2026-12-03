//! The Rust work alone, with no PHP: hashids encode/decode per call, same inputs as php/bench_hashids.php.
//! Same method: warm-up, 7 batches of >= 200 ms, median and spread in ns per call.
use php_trial::logic::Hashids;
use std::hint::black_box;
use std::time::Instant;

fn bench(name: &str, mut f: impl FnMut()) {
    let mut n: u64 = 1000;
    loop {
        let t = Instant::now();
        for _ in 0..n {
            f();
        }
        if t.elapsed().as_millis() >= 200 {
            break;
        }
        n *= 2;
    }
    let mut v: Vec<f64> = (0..7)
        .map(|_| {
            let t = Instant::now();
            for _ in 0..n {
                f();
            }
            t.elapsed().as_nanos() as f64 / n as f64
        })
        .collect();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!("{name:<44} {:>8.1} ns  (min {:.1}, max {:.1})", v[3], v[0], v[6]);
}

fn main() {
    let alpha = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890";
    let configs = [("default", Hashids::new(b"", 0, alpha).unwrap()), ("salt+min16", Hashids::new(b"this is my salt", 16, alpha).unwrap())];
    let inputs: [(&str, Vec<i64>); 3] = [("1 int", vec![12345]), ("3 ints", vec![1, 22, 333]), ("large int", vec![i64::MAX])];
    for (cname, h) in &configs {
        for (iname, nums) in &inputs {
            let mut out = Vec::with_capacity(64);
            h.encode(nums, &mut out);
            let id = out.clone();
            bench(&format!("{cname} encode {iname}"), || {
                let mut o = Vec::with_capacity(64);
                h.encode(black_box(nums), &mut o);
                black_box(o);
            });
            bench(&format!("{cname} decode {iname} ({})", String::from_utf8_lossy(&id)), || {
                let mut o = Vec::with_capacity(8);
                h.decode(black_box(&id), &mut o).unwrap();
                black_box(o);
            });
        }
    }
}
