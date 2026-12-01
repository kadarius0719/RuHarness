//! The computer's load now (docs/PERF-DESIGN.md, as built 2026-11-30): the
//! 1-minute load average, for the warning before a measurement on a busy
//! computer. Read from `/proc/loadavg` on Linux and `sysctl -n vm.loadavg`
//! on macOS; anything that cannot be read is `None` — no warning, never a
//! refusal.

use std::process::{Command, Stdio};

/// The 1-minute load average now, or `None` when it cannot be read.
pub fn load_now() -> Option<f64> {
    if cfg!(target_os = "linux") {
        let text = std::fs::read_to_string("/proc/loadavg").ok()?;
        return parse_proc_loadavg(&text);
    }
    if cfg!(target_os = "macos") {
        let out = Command::new("/usr/sbin/sysctl")
            .args(["-n", "vm.loadavg"])
            .env_clear()
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        return parse_sysctl_loadavg(&String::from_utf8_lossy(&out.stdout));
    }
    None
}

/// The first field of `/proc/loadavg` (`0.52 0.58 0.59 1/389 12345`).
pub(crate) fn parse_proc_loadavg(text: &str) -> Option<f64> {
    number(text.split_whitespace().next()?)
}

/// The first number of `sysctl -n vm.loadavg` (`{ 2.10 1.95 1.80 }`).
pub(crate) fn parse_sysctl_loadavg(text: &str) -> Option<f64> {
    let inner = text.trim().strip_prefix('{')?.trim_start();
    number(inner.split_whitespace().next()?)
}

/// A load: a finite number, not negative.
fn number(s: &str) -> Option<f64> {
    s.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0)
}

/// All this computer's cores, of either kind (0 when not known: then it
/// never reads as busy).
pub fn cores_now() -> usize {
    std::thread::available_parallelism().map_or(0, |n| n.get())
}

/// The warning a Measure dialog opens with when the computer is busy now
/// ([`harness_core::perf::words::busy_now_words`] on its load now and all
/// its cores); `None` when it is not, or its load cannot be read.
pub fn perf_busy_now_words() -> Option<String> {
    harness_core::perf::words::busy_now_words(load_now(), cores_now())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_load_parsers_read_both_forms_and_refuse_garbage() {
        assert_eq!(
            parse_proc_loadavg("0.52 0.58 0.59 1/389 12345\n"),
            Some(0.52)
        );
        assert_eq!(
            parse_proc_loadavg("18.07 15.00 9.10 3/900 1\n"),
            Some(18.07)
        );
        assert_eq!(parse_sysctl_loadavg("{ 2.10 1.95 1.80 }\n"), Some(2.10));
        assert_eq!(parse_sysctl_loadavg("{ 17.94 12.03 8.50 }"), Some(17.94));
        for garbage in [
            "",
            "\n",
            "{ }",
            "{",
            "2.10 1.95 1.80",
            "{ nan 1.0 1.0 }",
            "{ -1.0 1.0 1.0 }",
            "{ inf 1.0 1.0 }",
            "{ busy 1.0 1.0 }",
        ] {
            assert_eq!(parse_sysctl_loadavg(garbage), None, "{garbage:?}");
        }
        for garbage in ["", "load 1.0", "-0.5 1 1", "NaN 1 1"] {
            assert_eq!(parse_proc_loadavg(garbage), None, "{garbage:?}");
        }
    }
}
