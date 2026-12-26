//! What `/bin/kill` is given when the harness sends a signal. The numbers 0
//! and 1, and one that does not fit a process id, mean something else there
//! than a process of the harness's (`-0` is the caller's own group, `-1` every
//! process of the person's), so they are refused before a command is made.

/// The arguments of `/bin/kill` that send `signal` (its name or its number)
/// to the process `pid`, or, when `group`, to every process of the group it
/// leads. `None` for a number that names neither.
pub fn kill_args(signal: &str, pid: u32, group: bool) -> Option<[String; 3]> {
    if pid <= 1 || i32::try_from(pid).is_err() {
        return None;
    }
    let target = if group {
        format!("-{pid}")
    } else {
        pid.to_string()
    };
    Some([format!("-{signal}"), "--".to_string(), target])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only asked: nothing is sent.
    #[test]
    fn a_number_that_names_no_one_process_or_group_is_refused() {
        for group in [false, true] {
            // -1 as an unsigned number, and the least and the last that wrap.
            for pid in [0, 1, u32::MAX, 1 << 31, u32::MAX - 1] {
                assert_eq!(kill_args("KILL", pid, group), None, "{pid}");
            }
        }
        assert_eq!(
            kill_args("TERM", 2, false),
            Some(["-TERM", "--", "2"].map(String::from))
        );
        assert_eq!(
            kill_args("KILL", 70000, true),
            Some(["-KILL", "--", "-70000"].map(String::from))
        );
    }
}
