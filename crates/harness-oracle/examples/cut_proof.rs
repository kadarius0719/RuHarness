//! The proof that a real project's C file, cut into parts
//! (`harness_scan::cut_file`), is the same program. Run by hand, on a copy of
//! the project:
//!
//! ```text
//! cargo run --release -p harness-oracle --example cut_proof -- <work folder> <bytes a part> \
//!     tool <copy>/migration/tools/<tool> <file>,<file>… [<n>: run on every .zst file and every n-th other]
//! cargo run … -- <work folder> <bytes a part> one <a C file's copy> <flags>…
//! ```
//!
//! Every program built here runs inside the profile the judge gives a
//! person's features (`render_scenario_profile`, taken from the crate's own
//! source file, so it is the same text).

#[path = "../tests/common/cut_proof.rs"]
mod cut_proof;
#[allow(dead_code)]
#[path = "../src/sandbox.rs"]
mod sandbox;

use cut_proof::{compile, left_in, link, prove, CFile};
use std::collections::BTreeMap;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// How a run ended and all it said. The program's own files are read back
/// too ([`left_in`]): what it wrote is part of what it did.
#[derive(PartialEq, Eq, Debug, Clone)]
struct Ran {
    code: Option<i32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    files: BTreeMap<String, Vec<u8>>,
}

/// Run `program` with `args` in a fresh folder of its own holding `inputs`,
/// inside the judge's confinement: no network, no other program, nothing read
/// under the home folder but itself and that folder, nothing written
/// elsewhere. `None` after 60 seconds.
fn run(
    program: &Path,
    root: &Path,
    args: &[&str],
    inputs: &[(&str, &Path)],
    dir: &Path,
) -> Option<Ran> {
    static RUNS: AtomicUsize = AtomicUsize::new(0);
    assert!(
        Path::new(sandbox::SANDBOX_EXEC).exists(),
        "a program built from downloaded C runs in the sandbox or not at all"
    );
    let n = RUNS.fetch_add(1, Ordering::SeqCst);
    // One name length for every run: a program can print its folder.
    let tmp = dir.join(format!("run-{:08}-{n:08}", std::process::id()));
    let cwd = tmp.join("files");
    std::fs::create_dir_all(&cwd).expect("run folder");
    for (name, from) in inputs {
        std::fs::copy(from, cwd.join(name)).expect("input");
    }
    let host = sandbox::HostDirs::from_env().expect("host");
    let profile = sandbox::render_scenario_profile(&sandbox::RunSpec {
        host: &host,
        target_root: root,
        bin: program,
        read_files: &[],
        tmpdir: &tmp,
    })
    .expect("profile");
    // Read back and emptied through these, never by name: the program may write
    // this folder, and could put a link in a file's place.
    let stream = |name: &str| {
        std::fs::File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(tmp.join(name))
            .expect("stream")
    };
    let (mut stdout, mut stderr) = (stream("stdout"), stream("stderr"));
    let to = |stream: &std::fs::File| stream.try_clone().expect("stream");
    let mut child = Command::new(sandbox::SANDBOX_EXEC)
        .args(["-p", &profile])
        .arg(program)
        .args(args)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("TMPDIR", &tmp)
        .current_dir(&cwd)
        .stdin(Stdio::null())
        .stdout(to(&stdout))
        .stderr(to(&stderr))
        .spawn()
        .expect("sandbox-exec");
    let began = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().expect("wait") {
            break Some(status);
        }
        if began.elapsed() > Duration::from_secs(60) {
            child.kill().expect("our own child");
            child.wait().expect("wait");
            break None;
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    let files = left_in(&cwd);
    let read = |stream: &mut std::fs::File| {
        let mut said = Vec::new();
        stream.rewind().expect("stream");
        stream.read_to_end(&mut said).expect("stream");
        // The folders stay, their files empty: nothing is deleted here.
        stream.set_len(0).expect("stream");
        said
    };
    let (stdout, stderr) = (read(&mut stdout), read(&mut stderr));
    status.map(|status| Ran {
        code: status.code(),
        stdout,
        stderr,
        files,
    })
}

/// The files and flags of an accepted tool (`harness.toml`).
fn tool(ledger: &Path) -> (PathBuf, Vec<(String, CFile)>) {
    let text = std::fs::read_to_string(ledger.join("harness.toml")).expect("harness.toml");
    let config: toml::Table = text.parse().expect("toml");
    let root = ledger
        .ancestors()
        .find(|a| a.ends_with("migration"))
        .and_then(Path::parent)
        .expect("a project")
        .to_path_buf();
    let target = &config["target"];
    let flags: Vec<String> = target["configuration"]["flags"]
        .as_array()
        .expect("flags")
        .iter()
        .map(|f| f.as_str().expect("a flag").to_string())
        .collect();
    let files = target["files"]
        .as_array()
        .expect("files")
        .iter()
        .map(|f| {
            let rel = f["path"].as_str().expect("path").to_string();
            let mut flags = flags.clone();
            for dir in f["include_dirs"].as_array().expect("folders") {
                let dir = root.join(dir.as_str().expect("folder"));
                flags.push(format!("-I{}", dir.display()));
            }
            let path = root.join(&rel);
            (rel, CFile { path, flags })
        })
        .collect();
    (root, files)
}

/// Every regular file under `dir`, `migration` left out.
fn every_file(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("folder")
        .map(|e| e.expect("entry").path())
        .collect();
    entries.sort();
    for path in entries {
        let kind = path.symlink_metadata().expect("kind");
        if kind.is_dir() && !path.ends_with("migration") {
            every_file(&path, out);
        } else if kind.is_file() {
            out.push(path);
        }
    }
}

/// The ways the zstd program is run: those `harness inputs check` settled on,
/// and three of its long-distance, dictionary and many-thread modes.
const WAYS: [&[&str]; 12] = [
    &["-c", "{}"],
    &["-1", "-c", "{}"],
    &["-19", "-c", "{}"],
    &["-5", "-c", "{}"],
    &["-9", "-c", "{}"],
    &["-13", "-c", "{}"],
    &["-d", "-c", "{}"],
    &["-t", "{}"],
    &["--long=24", "-12", "-c", "{}"],
    &["-D", "dictionary", "-3", "-c", "{}"],
    &["-T3", "-B4096", "--ultra", "-20", "-v", "{}"],
    &[
        "--fast=5",
        "--no-check",
        "--target-compressed-block-size=1500",
        "-c",
        "{}",
    ],
];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let [dir, max_bytes, what, rest @ ..] = args.as_slice() else {
        panic!("a work folder, the bytes of a part, `tool` or `one`");
    };
    std::fs::create_dir_all(dir).expect("work folder");
    let dir = Path::new(dir).canonicalize().expect("work folder");
    let max_bytes = max_bytes.parse().expect("a number of bytes");
    match (*what, rest) {
        ("tool", [ledger, wanted, run @ ..]) => {
            let every = run.first().map(|n| n.parse().expect("a number"));
            a_tool(&dir, max_bytes, Path::new(ledger), wanted, every);
        }
        ("one", [file, flags @ ..]) => {
            let file = CFile {
                path: Path::new(file).canonicalize().expect("the file"),
                flags: flags.iter().map(|f| (*f).to_string()).collect(),
            };
            prove(&file, &[], max_bytes, &dir);
        }
        _ => panic!("`tool` or `one`"),
    }
}

/// What the pairs of runs gave.
#[derive(Debug, Default)]
#[allow(dead_code)] // Printed whole.
struct Tally {
    pairs: usize,
    /// Of those, where the C itself ends in an error.
    failed: usize,
    /// Where the C did not end in time.
    late: usize,
    /// Where the C does not agree with itself.
    unstable: Vec<String>,
    different: Vec<String>,
}

/// Cut the files `wanted` of a tool, build the program with and without the
/// cut, and run both on every compressed file of the project and every
/// `every`-th other one.
fn a_tool(dir: &Path, max_bytes: usize, ledger: &Path, wanted: &str, every: Option<usize>) {
    let ledger = ledger.canonicalize().expect("the tool's folder");
    let (root, files) = tool(&ledger);
    let mut objects = Vec::new();
    for (rel, file) in &files {
        let object = dir.join(format!("{}.whole.o", rel.replace('/', "-")));
        compile(file, None, &[], &object);
        objects.push(object);
    }
    let whole = dir.join("program-whole");
    link(&objects, &whole);

    let mut mixed: Vec<Vec<PathBuf>> = objects.iter().map(|o| vec![o.clone()]).collect();
    for rel in wanted.split(',') {
        let at = files
            .iter()
            .position(|(r, _)| r == rel)
            .unwrap_or_else(|| panic!("{rel} is no file of the program"));
        let others: Vec<PathBuf> = objects
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != at)
            .map(|(_, o)| o.clone())
            .collect();
        mixed[at] = prove(&files[at].1, &others, max_bytes, dir).objects;
    }
    let cut = dir.join("program-cut");
    link(&mixed.concat(), &cut);
    let Some(every) = every else {
        return;
    };

    let mut inputs = Vec::new();
    every_file(&root, &mut inputs);
    every_file(&ledger.join("inputs"), &mut inputs);
    // Every compressed file, few as they are: only those can be decompressed.
    let (compressed, others): (Vec<_>, Vec<_>) = inputs
        .into_iter()
        .partition(|p| p.extension().is_some_and(|e| e == "zst"));
    let inputs: Vec<PathBuf> = compressed
        .into_iter()
        .chain(others.into_iter().step_by(every.max(1)))
        .collect();
    let dictionary = root.join("lib/zstd.h");
    let jobs = inputs.len() * WAYS.len();
    let next = AtomicUsize::new(0);
    let one_job = |job: usize, tally: &mut Tally| {
        let input = &inputs[job / WAYS.len()];
        let name = input.file_name().and_then(|n| n.to_str()).expect("utf-8");
        let way = WAYS[job % WAYS.len()];
        let args: Vec<&str> = way
            .iter()
            .map(|a| if *a == "{}" { name } else { a })
            .collect();
        let mut given = vec![(name, input.as_path())];
        if way.contains(&"dictionary") {
            given.push(("dictionary", dictionary.as_path()));
        }
        let one = run(&whole, &root, &args, &given, dir);
        let two = run(&cut, &root, &args, &given, dir);
        tally.pairs += 1;
        tally.failed += usize::from(one.as_ref().is_some_and(|r| r.code != Some(0)));
        tally.late += usize::from(one.is_none());
        if one != two {
            let shown = format!("{args:?} on {}", input.display());
            // As the harness counts: a difference is one when the C agrees
            // with itself.
            if one == run(&whole, &root, &args, &given, dir) {
                tally.different.push(shown);
            } else {
                tally.unstable.push(shown);
            }
        }
    };
    let tallies: Vec<Tally> = std::thread::scope(|scope| {
        let work = || {
            let mut tally = Tally::default();
            loop {
                let job = next.fetch_add(1, Ordering::SeqCst);
                if job >= jobs {
                    return tally;
                }
                one_job(job, &mut tally);
            }
        };
        let workers: Vec<_> = (0..4).map(|_| scope.spawn(work)).collect();
        workers
            .into_iter()
            .map(|w| w.join().expect("a worker"))
            .collect()
    });
    let mut all = Tally::default();
    for tally in tallies {
        all.pairs += tally.pairs;
        all.failed += tally.failed;
        all.late += tally.late;
        all.unstable.extend(tally.unstable);
        all.different.extend(tally.different);
    }
    let bytes: Vec<u64> = inputs
        .iter()
        .map(|i| i.metadata().map_or(0, |m| m.len()))
        .collect();
    println!(
        "{} files ({} to {} bytes) in {} ways: {all:#?}",
        inputs.len(),
        bytes.iter().min().unwrap_or(&0),
        bytes.iter().max().unwrap_or(&0),
        WAYS.len(),
    );
    assert!(all.different.is_empty());
}
