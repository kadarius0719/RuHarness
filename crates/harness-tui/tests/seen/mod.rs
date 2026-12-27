//! The one way an end-to-end test signals a process that is not its own
//! child (the cockpit in the test's terminal, what the cockpit started): only
//! while the system says that the number is still the process the test found.
//! A number alone may name another program by then; with its start time it
//! does not, since a later process of the same number started later.

use std::process::{Child, Command, Stdio};

/// What a process may be found under: the test's own child, or a process
/// found the same way before it.
pub trait Parent {
    /// Its number, while it is the parent meant.
    fn number(&self) -> Option<u32>;
}

/// A child the test holds and has not waited for.
impl Parent for Child {
    fn number(&self) -> Option<u32> {
        Some(self.id())
    }
}

impl Parent for Seen {
    fn number(&self) -> Option<u32> {
        self.is_still_it().then_some(self.pid)
    }
}

/// A process the test found, as the system knew it then.
#[derive(Debug, Clone)]
pub struct Seen {
    pub pid: u32,
    started: String,
}

/// `ps -o <first>= -o lstart= -p <pid>`, one call: the first as a number, and
/// when the process started. `None` when there is no such process.
fn asked(first: &str, pid: u32) -> Option<(u32, String)> {
    let out = Command::new("/bin/ps")
        .args(["-o", &format!("{first}="), "-o", "lstart="])
        .args(["-p", &pid.to_string()])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let line = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let (first, started) = line.split_once(char::is_whitespace)?;
    let started = started.trim();
    (!started.is_empty()).then_some((first.parse().ok()?, started.to_string()))
}

/// The process `pid`, found under `parent`; an error when the system does not
/// say that `parent` is its parent now.
pub fn seen(pid: u32, parent: &impl Parent) -> Result<Seen, String> {
    let parent = parent
        .number()
        .ok_or_else(|| format!("the parent of {pid} is gone"))?;
    found(pid, parent)
}

fn found(pid: u32, parent: u32) -> Result<Seen, String> {
    if pid <= 1 || parent <= 1 {
        return Err(format!("{pid} under {parent}: no process of a test's"));
    }
    match asked("ppid", pid) {
        Some((is, started)) if is == parent => Ok(Seen { pid, started }),
        Some((is, _)) => Err(format!("{pid} is under {is}, not under {parent}")),
        None => Err(format!("{pid} is gone")),
    }
}

impl Seen {
    fn is_still_it(&self) -> bool {
        asked("ppid", self.pid).is_some_and(|(_, started)| started == self.started)
    }

    /// Send `sig` to it or, when `group`, to the group it leads: only when the
    /// system says, the moment before, that it is still the process found.
    /// Else nothing is sent, and the error says why.
    pub fn signal(&self, sig: &str, group: bool) -> Result<(), String> {
        let gone = || format!("{} is not the process found any more", self.pid);
        let (leader, started) = asked("pgid", self.pid).ok_or_else(gone)?;
        if started != self.started {
            return Err(gone());
        }
        if group {
            if leader != self.pid {
                return Err(format!("{} does not lead its group", self.pid));
            }
            let (own, _) = asked("pgid", std::process::id()).ok_or("the test's own group")?;
            assert_ne!(leader, own, "the test's own group");
        }
        // Refuses a number that names no one process or group.
        let args = harness_core::signal_target::kill_args(sig, self.pid, group)
            .ok_or_else(|| format!("{} names no one process", self.pid))?;
        let sent = Command::new("/bin/kill")
            .args(args)
            .stderr(Stdio::null())
            .status();
        match sent {
            Ok(s) if s.success() => Ok(()),
            other => Err(format!("{sig} to {} was not sent: {other:?}", self.pid)),
        }
    }
}

/// The test's own child, ended and waited for.
struct Own(Child);

impl Drop for Own {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A process found under another parent, a number that names none, and one
/// that started at another time than the one found: nothing is sent. The same
/// process as found gets its signal.
#[test]
fn only_the_process_found_is_signalled() {
    use std::os::unix::process::ExitStatusExt;
    let me = std::process::id();
    let mut own = Own(Command::new("/bin/sleep").arg("60").spawn().unwrap());
    let pid = own.0.id();
    assert!(found(pid, pid).is_err(), "under another parent");
    assert!(found(0, me).is_err() && found(1, me).is_err());
    let it = found(pid, me).unwrap();
    let other = Seen {
        started: "Thu Jan  1 00:00:00 1970".into(),
        ..it.clone()
    };
    assert!(other.number().is_none());
    assert!(other.signal("KILL", false).is_err());
    let none = Seen {
        pid: 1,
        ..it.clone()
    };
    assert!(none.signal("KILL", false).is_err());
    // It leads no group (it is in the test's): no group is signalled.
    assert!(it.signal("KILL", true).is_err());
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(own.0.try_wait().unwrap(), None, "it goes on");
    it.signal("TERM", false).unwrap();
    assert_eq!(own.0.wait().unwrap().signal(), Some(15));
}
