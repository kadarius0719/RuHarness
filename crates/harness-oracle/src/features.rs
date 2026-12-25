//! The person's features in `verify` (docs/FEATURES-DESIGN.md §4, §6): each
//! scenario run on the all-C program and on the mixed one — C, mixed, C —
//! and one `feature:<feature>/<scenario>` check per scenario whose C side is
//! usable; every other scenario is a recorded skip whose reason the C side,
//! the file or the plan decides, never the candidate.

use crate::confine::{shown_len, shown_offset, Confinement, Given, Left, ScenarioEnd, ScenarioRun};
use crate::exec::Runner;
use crate::{
    build_whole_c, build_whole_mixed, irregular_c_file, program_c_files, Prepared, WholePrograms,
};
use harness_core::config::TargetContext;
use harness_core::error::Error;
use harness_core::features::{self, FeatureSnapshot, Scenario, SkipReason, INVALID_DIGEST};
use harness_core::timings::Stopwatch;
use harness_core::verdict::{Check, VerdictInputs};
use harness_core::Unit;
use std::path::{Path, PathBuf};

/// What the feature step needs from the verification in progress.
pub(crate) struct FeatureStepCtx<'a> {
    pub target: &'a TargetContext,
    pub prep: &'a Prepared,
    pub unit: &'a Unit,
    pub runner: &'a Runner,
    pub confined: &'a Confinement<'a>,
    pub rust_lib: &'a Path,
    /// Every other accepted piece, as the program stands: the mixed
    /// program links their staticlibs too.
    pub others: &'a [crate::deps::Input],
    /// The programs the whole-program check built, when it ran.
    pub whole: Option<&'a WholePrograms>,
    pub features: &'a FeatureSnapshot,
    /// The program digest, taken before anything was built (review O6).
    pub program: &'a str,
    pub inputs: &'a mut VerdictInputs,
    pub checks: &'a mut Vec<Check>,
    /// The run's stopwatch: the step is timed as the check `features`.
    pub watch: &'a mut Stopwatch,
}

/// Run the feature step (§6.1) and record its fields in `inputs`.
pub(crate) fn feature_step(ctx: &mut FeatureStepCtx<'_>) -> Result<(), Error> {
    let features = match ctx.features {
        FeatureSnapshot::None => return Ok(()),
        FeatureSnapshot::Invalid(_) => {
            ctx.inputs.features = INVALID_DIGEST.to_string();
            ctx.inputs.program = ctx.program.to_string();
            return Ok(());
        }
        FeatureSnapshot::Valid { features, digest } => {
            ctx.inputs.features = digest.clone();
            ctx.inputs.program = ctx.program.to_string();
            features
        }
    };
    if features.scenarios.is_empty() {
        return Ok(());
    }
    ctx.watch.check("features");
    let skip_all = |ctx: &mut FeatureStepCtx<'_>, reason: SkipReason| {
        for scenario in &features.scenarios {
            ctx.inputs
                .features_skipped
                .push(features::skip_entry(scenario, reason));
        }
    };

    // 1. Not part of the program: the shared whole builds need every
    // `replaces` entry among the program's top-level `.c`.
    // A top-level `.c` the build cannot take (a dangling link, one leaving
    // the target): the tree's doing, never the candidate's — a skip, as
    // nothing about features blocks work (review O1).
    // So is one that is not a regular file (a FIFO named `x.c`).
    let c_files = match program_c_files(ctx.prep, ctx.unit) {
        Ok(files) if irregular_c_file(&files).is_none() => files,
        Ok(_) => {
            skip_all(ctx, SkipReason::CSideBuildFailed);
            return Ok(());
        }
        Err(Error::Interrupted) => return Err(Error::Interrupted),
        Err(_) => {
            skip_all(ctx, SkipReason::CSideBuildFailed);
            return Ok(());
        }
    };
    if crate::perf::build::kept_c_files(&c_files, &crate::replace_paths(ctx.prep)).is_err() {
        skip_all(ctx, SkipReason::NotInProgram);
        return Ok(());
    }

    // 2. The C program: the whole-program check's build when it ran (a
    // failure of the all-C build there already ended verify, as today),
    // else built here — a failure is the C side's (the link decides one
    // `main`), never the candidate's.
    // The C program's bytes as built — taken at the build, before any
    // candidate run (fix check O3: the whole-program check's runs come
    // first when it is configured).
    // 3. The mixed program does not link (there, when the whole-program
    // check is red for it, or here): every scenario fails, closed.
    let (c_bin, c_digest, mixed_bin) = match ctx.whole {
        Some(built) => (built.c.clone(), built.c_digest.clone(), built.mixed.clone()),
        None => match build_whole_c(
            ctx.prep,
            ctx.runner,
            ctx.confined.host.is_some(),
            &c_files,
            ctx.watch,
        ) {
            Err(Error::Interrupted) => return Err(Error::Interrupted),
            Err(_) => {
                skip_all(ctx, SkipReason::CSideBuildFailed);
                return Ok(());
            }
            Ok(c) => {
                let digest = harness_core::hash::file_hash(&c.path)?;
                ctx.watch.part("build the program with the Rust in it");
                let mixed = match build_whole_mixed(
                    ctx.prep,
                    ctx.runner,
                    &c_files,
                    ctx.rust_lib,
                    ctx.others,
                    c.kept.as_ref(),
                ) {
                    Ok(Ok(bin)) => Some(bin),
                    Err(Error::Interrupted) => return Err(Error::Interrupted),
                    Ok(Err(_)) | Err(_) => None,
                };
                (c.path, digest, mixed)
            }
        },
    };

    ctx.watch.part("run the scenarios");
    let run_path = ctx
        .prep
        .build
        .join("f")
        .join(features::program_name(&ctx.target.config));
    // The C program's bytes, checked before every C run (review O3): without
    // the sandbox a candidate run can write the build dir, and a C side it
    // changed must fail the check, never become a skip or a pass.
    let c_changed = || harness_core::hash::file_hash(&c_bin).map_or(true, |now| now != c_digest);
    let mut tampered = false;
    for scenario in &features.scenarios {
        let argv = scenario.argv();
        let args: Vec<&str> = argv.iter().map(String::as_str).collect();
        let Some(mixed_bin) = &mixed_bin else {
            ctx.checks.push(Check {
                name: scenario.check_name(),
                passed: false,
                detail: features::MIXED_LINK_DETAIL.into(),
            });
            continue;
        };
        // The bytes of the files it names, read once with the snapshot
        // (§14.1): a file the run cannot use is the scenario's problem — a
        // skip, never a check, and the other scenarios still run.
        let bytes = match features.for_a_run(scenario) {
            Ok(bytes) => bytes,
            Err(unusable) => {
                ctx.inputs
                    .features_skipped
                    .push(features::skip_entry(scenario, unusable.skip()));
                continue;
            }
        };
        let given = Given::of(scenario, bytes.as_deref());
        let run = |bin: &Path| -> Result<ScenarioRun, Error> {
            place(bin, &run_path)?;
            ctx.confined.run_scenario(
                &run_path,
                &args,
                given,
                None,
                scenario.stdout,
                &scenario.variables(),
            )
        };
        tampered = tampered || c_changed();
        if tampered {
            ctx.checks.push(Check {
                name: scenario.check_name(),
                passed: false,
                detail: crate::C_PROGRAM_CHANGED.into(),
            });
            continue;
        }
        let c1 = run(&c_bin)?;
        // A first C run that did not exit decides the skip: the mixed side
        // and the second C run would add nothing but time.
        if let Some(reason) = c_side_problem(&c1, &c1) {
            ctx.inputs
                .features_skipped
                .push(features::skip_entry(scenario, reason));
            continue;
        }
        let mixed = run(mixed_bin)?;
        if c_changed() {
            tampered = true;
            ctx.checks.push(Check {
                name: scenario.check_name(),
                passed: false,
                detail: crate::C_PROGRAM_CHANGED.into(),
            });
            continue;
        }
        let c2 = run(&c_bin)?;
        match c_side_problem(&c1, &c2) {
            Some(reason) => ctx
                .inputs
                .features_skipped
                .push(features::skip_entry(scenario, reason)),
            None => ctx.checks.push(scenario_check(
                scenario,
                &c1,
                &c2,
                &mixed,
                ctx.runner.timeout.as_secs(),
            )),
        }
    }
    Ok(())
}

/// Copy `bin` to the one path every run of a scenario uses (§4.1 step 1).
pub(crate) fn place(bin: &Path, run_path: &Path) -> Result<(), Error> {
    if let Some(dir) = run_path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    }
    let tmp: PathBuf = run_path.with_extension("next");
    std::fs::copy(bin, &tmp).map_err(|e| Error::io(&tmp, e))?;
    std::fs::rename(&tmp, run_path).map_err(|e| Error::io(run_path, e))
}

/// Why the C side of a scenario cannot be a check (§4.2), or `None` when
/// both C runs exited normally with identical results — the files they left
/// included, their times aside. A C run that left more files than the
/// snapshot's cap overflows, as one that printed more than the output cap.
pub(crate) fn c_side_problem(first: &ScenarioRun, second: &ScenarioRun) -> Option<SkipReason> {
    for run in [first, second] {
        match run.end {
            ScenarioEnd::Exited(_) => {}
            ScenarioEnd::Signaled(_) => return Some(SkipReason::CSideCrashed),
            ScenarioEnd::TimedOut => return Some(SkipReason::CSideTimedOut),
            ScenarioEnd::Overflow => return Some(SkipReason::CSideOverflow),
            ScenarioEnd::ExecFailed => return Some(SkipReason::CSideExecFailed),
        }
        if run.after == Left::TooMuch {
            return Some(SkipReason::CSideOverflow);
        }
    }
    (!first.same_result(second)).then_some(SkipReason::CSideUnstable)
}

/// The check of a scenario whose C side is usable (§4.2, §6.2): the mixed
/// side must exit with the same code, byte-identical streams, and leave the
/// same files as the first C run `c` — with the times the two C runs (`c`,
/// `c2`) agree on. The detail is the harness's words and numbers — never the
/// program's bytes, never a file's name, never the arguments.
pub(crate) fn scenario_check(
    scenario: &Scenario,
    c: &ScenarioRun,
    c2: &ScenarioRun,
    mixed: &ScenarioRun,
    timeout_secs: u64,
) -> Check {
    let name = scenario.check_name();
    let failed = |detail: String| Check {
        name: name.clone(),
        passed: false,
        detail,
    };
    let c_code = match c.end {
        ScenarioEnd::Exited(code) => code,
        _ => return failed("internal: the C side was not usable".into()),
    };
    let m_code = match mixed.end {
        ScenarioEnd::Exited(code) => code,
        ScenarioEnd::Signaled(n) => return failed(format!("candidate run failed: signal {n}")),
        ScenarioEnd::TimedOut => {
            return failed(format!(
                "candidate run failed: timed out after {timeout_secs}s"
            ))
        }
        ScenarioEnd::Overflow => {
            return failed("candidate run failed: more output than the cap".into())
        }
        ScenarioEnd::ExecFailed => return failed("candidate run failed: could not start".into()),
    };
    let mut parts: Vec<String> = Vec::new();
    if c_code != m_code {
        parts.push(format!("exit {c_code} vs exit {m_code}"));
    }
    // Lengths and offsets as a person reads the streams (no `$$` escape),
    // not the rewritten bytes'.
    for (stream, a, b) in [
        ("stdout", &c.stdout, &mixed.stdout),
        ("stderr", &c.stderr, &mixed.stderr),
    ] {
        if a != b {
            parts.push(format!(
                "{stream} differs (lens {} vs {}, first diff at byte {})",
                shown_len(a),
                shown_len(b),
                shown_offset(a, crate::first_diff(a, b))
            ));
        }
    }
    let [left, left2, mixed_left] = c.told([&c.after, &c2.after, &mixed.after]);
    parts.extend(crate::left::differences(&left, &left2, &mixed_left));
    if !parts.is_empty() {
        return failed(parts.join("; "));
    }
    let stream = |label: &str, bytes: &[u8]| {
        let len = shown_len(bytes);
        if len == 0 {
            format!("{label} empty")
        } else {
            format!("{label} {len} bytes identical")
        }
    };
    let mut detail = format!(
        "exit {c_code}; {}; {}",
        stream("stdout", &c.stdout),
        stream("stderr", &c.stderr)
    );
    // A run that touched nothing reads as it always has (recorded verdicts
    // keep their words); one that left files says how many it compared.
    if c.after != c.before {
        if let Left::Entries(left) = &left {
            let n = left.len();
            detail.push_str(&format!(
                "; {n} {} identical",
                if n == 1 { "file" } else { "files" }
            ));
        }
    }
    Check {
        name,
        passed: true,
        detail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review O3: without the sandbox a candidate run can write the build
    /// dir. A C program that changed between its runs fails the scenario and
    /// every later one — never a skip, never a pass against itself.
    #[test]
    fn a_c_program_changed_between_its_runs_fails_never_skips() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = crate::testutil::TempDir::new("feat-tamper");
        let root = tmp.path().to_path_buf();
        let write = |rel: &str, text: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            path
        };
        write(
            "harness.toml",
            "schema_version = 1\n[target]\nname = \"tool\"\nsource_dir = \"src\"\n\
             [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
        );
        write("src/main.c", "int main(void) { return 0; }\n");
        write("src/unit.c", "int unit(void) { return 1; }\n");
        write("migration/units/u-unit/driver.c", "\n");
        std::fs::create_dir_all(root.join("migration/units/u-unit/unit_rs")).unwrap();
        harness_core::adopt::testing::adopt(&root);
        let target = TargetContext::load(&root).unwrap();
        let unit: Unit = toml::from_str(
            "id = \"u-unit\"\nstatus = \"pending\"\nfiles = [\"src/unit.c\"]\n\
             symbols = [\"unit\"]\n\n[oracle]\nkind = \"c-abi-differential\"\n\
             driver = \"migration/units/u-unit/driver.c\"\nrust_crate = \"unit_rs\"\n\
             replaces = [\"src/unit.c\"]\n",
        )
        .unwrap();
        let prep = crate::Prepared::new(&target, &unit).unwrap();
        // The C "program" says hi; the mixed one says hi too — and, as a
        // candidate could unsandboxed, rewrites the C one (still saying hi).
        let script = |path: &Path, text: &str| {
            std::fs::write(path, text).unwrap();
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        let c = prep.build.join("whole_c");
        let mixed = prep.build.join("whole_mixed");
        script(&c, "#!/bin/sh\necho hi\n");
        script(
            &mixed,
            &format!(
                "#!/bin/sh\nprintf '#!/bin/sh\\necho hi # changed\\n' > '{}'\necho hi\n",
                c.display()
            ),
        );
        let text = "schema_version = 1\n[[feature]]\nid = \"f\"\nname = \"F\"\n\
                    [[scenario]]\nfeature = \"f\"\nid = \"a\"\nargs = [\"x\"]\n\
                    [[scenario]]\nfeature = \"f\"\nid = \"b\"\nargs = [\"y\"]\n";
        let parsed = features::parse(text, Path::new("features.toml"), "migration").unwrap();
        let snapshot = FeatureSnapshot::Valid {
            digest: features::features_digest(&parsed, &target.config),
            features: parsed,
        };
        let runner = Runner {
            cwd: root.clone(),
            work: crate::exec::work_dir().expect("work folder"),
            root: root.clone(),
            allowlist: Vec::new(),
            timeout: std::time::Duration::from_secs(30),
            max_output: crate::exec::DEFAULT_MAX_OUTPUT,
            tool_profile: None,
            tool_tmpdir: None,
        };
        let confined = Confinement {
            runner: &runner,
            host: None,
            target_root: &root,
        };
        let whole = WholePrograms {
            c_digest: harness_core::hash::file_hash(&c).unwrap(),
            c: c.clone(),
            mixed: Some(mixed.clone()),
        };
        let (mut inputs, mut checks) = (VerdictInputs::default(), Vec::new());
        feature_step(&mut FeatureStepCtx {
            target: &target,
            prep: &prep,
            unit: &unit,
            runner: &runner,
            confined: &confined,
            rust_lib: Path::new("/nonexistent"),
            others: &[],
            whole: Some(&whole),
            features: &snapshot,
            program: "",
            inputs: &mut inputs,
            checks: &mut checks,
            watch: &mut Stopwatch::start(),
        })
        .unwrap();
        assert!(inputs.features_skipped.is_empty(), "{inputs:?}");
        assert_eq!(checks.len(), 2, "{checks:?}");
        for check in &checks {
            assert!(!check.passed, "{check:?}");
            assert_eq!(check.detail, crate::C_PROGRAM_CHANGED);
        }

        // Rewritten before the feature step (by the whole-program check's
        // candidate runs): the reference is the build's, so every scenario
        // fails from the first (fix check O3).
        script(&c, "#!/bin/sh\necho hi\n");
        let built_digest = harness_core::hash::file_hash(&c).unwrap();
        script(&c, "#!/bin/sh\necho hi # rewritten\n");
        script(&mixed, "#!/bin/sh\necho hi\n");
        let whole = WholePrograms {
            c_digest: built_digest,
            c: c.clone(),
            mixed: Some(mixed.clone()),
        };
        let (mut inputs, mut checks) = (VerdictInputs::default(), Vec::new());
        feature_step(&mut FeatureStepCtx {
            target: &target,
            prep: &prep,
            unit: &unit,
            runner: &runner,
            confined: &confined,
            rust_lib: Path::new("/nonexistent"),
            others: &[],
            whole: Some(&whole),
            features: &snapshot,
            program: "",
            inputs: &mut inputs,
            checks: &mut checks,
            watch: &mut Stopwatch::start(),
        })
        .unwrap();
        assert_eq!(checks.len(), 2, "{checks:?}");
        assert!(checks
            .iter()
            .all(|c| !c.passed && c.detail == crate::C_PROGRAM_CHANGED));
    }

    /// The feature step on two shell scripts standing in for the C program
    /// and the mixed one, unsandboxed, with `features` as the file.
    fn step_on_scripts(
        tag: &str,
        c_script: &str,
        mixed_script: Option<&str>,
        features_text: &str,
    ) -> (VerdictInputs, Vec<Check>) {
        use std::os::unix::fs::PermissionsExt;
        let tmp = crate::testutil::TempDir::new(tag);
        let root = tmp.path().to_path_buf();
        let write = |rel: &str, text: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
        };
        write(
            "harness.toml",
            "schema_version = 1\n[target]\nname = \"tool\"\nsource_dir = \"src\"\n\
             [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
        );
        write("src/main.c", "int main(void) { return 0; }\n");
        write("src/unit.c", "int unit(void) { return 1; }\n");
        write("migration/units/u-unit/driver.c", "\n");
        std::fs::create_dir_all(root.join("migration/units/u-unit/unit_rs")).unwrap();
        harness_core::adopt::testing::adopt(&root);
        let target = TargetContext::load(&root).unwrap();
        let unit: Unit = toml::from_str(
            "id = \"u-unit\"\nstatus = \"pending\"\nfiles = [\"src/unit.c\"]\n\
             symbols = [\"unit\"]\n\n[oracle]\nkind = \"c-abi-differential\"\n\
             driver = \"migration/units/u-unit/driver.c\"\nrust_crate = \"unit_rs\"\n\
             replaces = [\"src/unit.c\"]\n",
        )
        .unwrap();
        let prep = crate::Prepared::new(&target, &unit).unwrap();
        let script = |path: &Path, text: &str| {
            std::fs::write(path, text).unwrap();
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        let c = prep.build.join("whole_c");
        let mixed = prep.build.join("whole_mixed");
        script(&c, c_script);
        if let Some(text) = mixed_script {
            script(&mixed, text);
        }
        let parsed = features::parse(features_text, Path::new("features.toml"), "migration")
            .expect("features");
        let snapshot = FeatureSnapshot::Valid {
            digest: features::features_digest(&parsed, &target.config),
            features: parsed,
        };
        let runner = Runner {
            cwd: root.clone(),
            work: crate::exec::work_dir().expect("work folder"),
            root: root.clone(),
            allowlist: Vec::new(),
            timeout: std::time::Duration::from_secs(30),
            max_output: crate::exec::DEFAULT_MAX_OUTPUT,
            tool_profile: None,
            tool_tmpdir: None,
        };
        let confined = Confinement {
            runner: &runner,
            host: None,
            target_root: &root,
        };
        let whole = WholePrograms {
            c_digest: harness_core::hash::file_hash(&c).unwrap(),
            c: c.clone(),
            mixed: mixed_script.map(|_| mixed),
        };
        let (mut inputs, mut checks) = (VerdictInputs::default(), Vec::new());
        feature_step(&mut FeatureStepCtx {
            target: &target,
            prep: &prep,
            unit: &unit,
            runner: &runner,
            confined: &confined,
            rust_lib: Path::new("/nonexistent"),
            others: &[],
            whole: Some(&whole),
            features: &snapshot,
            program: "",
            inputs: &mut inputs,
            checks: &mut checks,
            watch: &mut Stopwatch::start(),
        })
        .unwrap();
        (inputs, checks)
    }

    /// The whole-program check built the C program and the mixed one did
    /// not link (a red `whole-program` check): every scenario fails, closed,
    /// in the feature step's usual words.
    #[test]
    fn a_mixed_program_that_did_not_link_fails_every_scenario() {
        let text = "schema_version = 1\n[[feature]]\nid = \"f\"\nname = \"F\"\n\
                    [[scenario]]\nfeature = \"f\"\nid = \"a\"\nargs = [\"x\"]\n\
                    [[scenario]]\nfeature = \"f\"\nid = \"b\"\nargs = [\"y\"]\n";
        let (inputs, checks) = step_on_scripts("feat-nolink", "#!/bin/sh\necho hi\n", None, text);
        assert!(inputs.features_skipped.is_empty(), "{inputs:?}");
        let got: Vec<(&str, bool, &str)> = checks
            .iter()
            .map(|c| (c.name.as_str(), c.passed, c.detail.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("feature:f/a", false, features::MIXED_LINK_DETAIL),
                ("feature:f/b", false, features::MIXED_LINK_DETAIL),
            ]
        );
    }

    /// The files a run leaves in its folder are compared (2026-11-29): the
    /// mixed program must leave the C program's files — names, kinds,
    /// permissions, contents, and the times the C program sets itself — and
    /// a C program that leaves other files each run is a skip.
    #[test]
    fn the_files_a_run_leaves_are_compared() {
        let c = "#!/bin/sh\ncase \"$1\" in\n\
                 same|bytes|gone) printf data > out.bin ;;\n\
                 mode) printf data > out.bin; chmod 640 out.bin ;;\n\
                 random) head -c 16 /dev/urandom > r.bin ;;\n\
                 time|timeok) cp \"$2\" copy.txt; touch -r \"$2\" copy.txt ;;\n\
                 esac\n";
        let mixed = "#!/bin/sh\ncase \"$1\" in\n\
                     same) printf data > out.bin ;;\n\
                     bytes) printf datum > out.bin ;;\n\
                     mode) printf data > out.bin; chmod 600 out.bin ;;\n\
                     random) head -c 16 /dev/urandom > r.bin ;;\n\
                     time) cp \"$2\" copy.txt ;;\n\
                     timeok) cp \"$2\" copy.txt; touch -r \"$2\" copy.txt ;;\n\
                     esac\n";
        let mut text = String::from(
            "schema_version = 1\n[[feature]]\nid = \"f\"\nname = \"F\"\n\
             [[feature]]\nid = \"g\"\nname = \"G\"\n",
        );
        for (feature, id) in [
            ("f", "none"),
            ("f", "same"),
            ("f", "bytes"),
            ("f", "mode"),
            ("f", "gone"),
            ("g", "random"),
            ("g", "time"),
            ("g", "timeok"),
        ] {
            text.push_str(&format!(
                "[[scenario]]\nfeature = \"{feature}\"\nid = \"{id}\"\n\
                 args = [\"{id}\", \"{{input}}\"]\ninput = \"sample:text\"\n"
            ));
        }
        let (inputs, checks) = step_on_scripts("feat-files", c, Some(mixed), &text);
        assert_eq!(inputs.features_skipped, ["g/random: c-side-unstable"]);
        let got: Vec<(String, bool, String)> = checks
            .iter()
            .map(|c| (c.name.clone(), c.passed, c.detail.clone()))
            .collect();
        let want = |name: &str, passed: bool, detail: &str| {
            (format!("feature:{name}"), passed, detail.to_string())
        };
        assert_eq!(
            got,
            [
                want("f/none", true, "exit 0; stdout empty; stderr empty"),
                want(
                    "f/same",
                    true,
                    "exit 0; stdout empty; stderr empty; 2 files identical"
                ),
                want(
                    "f/bytes",
                    false,
                    "file 1 of 2 differs: contents (sizes 4 vs 5)"
                ),
                want(
                    "f/mode",
                    false,
                    "file 1 of 2 differs: permissions (640 vs 600)"
                ),
                want("f/gone", false, "files left differ (2 vs 1)"),
                want("g/time", false, "file 1 of 2 differs: modification time"),
                want(
                    "g/timeok",
                    true,
                    "exit 0; stdout empty; stderr empty; 2 files identical"
                ),
            ]
        );
    }

    /// `stdout = "file"`: the program's stdout is a regular file, so a
    /// program that asks (`test -f /dev/fd/1`) answers otherwise than on a
    /// pipe — and a candidate that answers "file" always is caught on the
    /// pipe, passes on the file.
    #[test]
    fn a_scenario_may_print_to_a_file() {
        let c = "#!/bin/sh\nif test -f /dev/fd/1; then echo file; else echo pipe; fi\n";
        let mixed = "#!/bin/sh\necho file\n";
        let text = "schema_version = 1\n[[feature]]\nid = \"f\"\nname = \"F\"\n\
                    [[scenario]]\nfeature = \"f\"\nid = \"piped\"\nargs = [\"x\"]\n\
                    [[scenario]]\nfeature = \"f\"\nid = \"filed\"\nargs = [\"x\"]\n\
                    stdout = \"file\"\n";
        let (inputs, checks) = step_on_scripts("feat-stdout", c, Some(mixed), text);
        assert!(inputs.features_skipped.is_empty(), "{inputs:?}");
        assert_eq!(checks.len(), 2, "{checks:?}");
        assert!(!checks[0].passed);
        assert_eq!(
            checks[0].detail,
            "stdout differs (lens 5 vs 5, first diff at byte 0)"
        );
        assert!(checks[1].passed, "{:?}", checks[1]);
        assert_eq!(
            checks[1].detail,
            "exit 0; stdout 5 bytes identical; stderr empty"
        );
    }

    fn run(end: ScenarioEnd, stdout: &str, stderr: &str) -> ScenarioRun {
        ScenarioRun {
            end,
            stdout: stdout.as_bytes().to_vec(),
            stderr: stderr.as_bytes().to_vec(),
            collected: None,
            before: Left::empty(),
            after: Left::empty(),
            beside: Vec::new(),
        }
    }

    fn scenario() -> Scenario {
        Scenario {
            feature: "zlib".into(),
            id: "text".into(),
            args: vec!["--zlib".into(), "-c".into(), "{input}".into()],
            input: Some(harness_core::features::Input::Sample(
                harness_core::features::Sample::Text,
            )),
            files: Vec::new(),
            stdin: None,
            stdout: harness_core::features::Stdout::Pipe,
            env: Default::default(),
        }
    }

    /// A run that left files, as `entries` (path, bytes, mode, seconds).
    fn leaving(base: &ScenarioRun, entries: &[(&str, &[u8], u32, u64)]) -> ScenarioRun {
        let mut run = base.clone();
        run.after = Left::Entries(
            entries
                .iter()
                .map(|(path, bytes, mode, secs)| crate::left::Entry {
                    path: path.as_bytes().to_vec(),
                    kind: crate::left::Kind::File,
                    mode: *mode,
                    size: bytes.len() as u64,
                    content: Some(harness_core::hash::bytes_hash(bytes)),
                    target: None,
                    mtime: Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(*secs)),
                })
                .collect(),
        );
        run
    }

    #[test]
    fn the_files_left_have_their_words_pass_and_fail() {
        let s = scenario();
        let ok = run(ScenarioEnd::Exited(0), "", "");
        let one = leaving(&ok, &[("out", b"x", 0o644, 1)]);
        let pass = scenario_check(&s, &one, &one, &one.clone(), 1);
        assert_eq!(
            pass.detail,
            "exit 0; stdout empty; stderr empty; 1 file identical"
        );
        let mut untouched = one.clone();
        untouched.before = untouched.after.clone();
        assert_eq!(
            scenario_check(&s, &untouched, &untouched, &untouched.clone(), 1).detail,
            "exit 0; stdout empty; stderr empty",
            "a run that touched nothing reads as before"
        );
        let two = leaving(&ok, &[("a", b"x", 0o644, 1), ("b", b"y", 0o644, 1)]);
        assert_eq!(
            scenario_check(&s, &two, &two, &two.clone(), 1).detail,
            "exit 0; stdout empty; stderr empty; 2 files identical"
        );
        let other = leaving(&ok, &[("a", b"x", 0o600, 1), ("b", b"yy", 0o644, 1)]);
        let check = scenario_check(&s, &two, &two, &other, 1);
        assert!(!check.passed);
        assert_eq!(
            check.detail,
            "file 1 of 2 differs: permissions (644 vs 600); file 2 of 2 differs: contents \
             (sizes 1 vs 2)"
        );
        // Joined after the streams' parts.
        let mut printed = other.clone();
        printed.stdout = b"z".to_vec();
        assert_eq!(
            scenario_check(&s, &two, &two, &printed, 1).detail,
            "stdout differs (lens 0 vs 1, first diff at byte 0); file 1 of 2 differs: \
             permissions (644 vs 600); file 2 of 2 differs: contents (sizes 1 vs 2)"
        );
        let mut too_much = ok.clone();
        too_much.after = Left::TooMuch;
        let check = scenario_check(&s, &two, &two, &too_much, 1);
        assert!(!check.passed);
        assert_eq!(
            check.detail,
            "candidate run failed: left more files than the cap"
        );
        // The C side: a look past the cap overflows, other files are unstable.
        assert_eq!(
            c_side_problem(&too_much, &too_much),
            Some(SkipReason::CSideOverflow)
        );
        assert_eq!(
            c_side_problem(&two, &too_much),
            Some(SkipReason::CSideOverflow)
        );
        assert_eq!(
            c_side_problem(&two, &other),
            Some(SkipReason::CSideUnstable)
        );
        let later = leaving(&ok, &[("a", b"x", 0o644, 9), ("b", b"y", 0o644, 9)]);
        assert_eq!(
            c_side_problem(&two, &later),
            None,
            "times are not stability"
        );
        // A time both C runs agree on is compared; one they do not is not.
        assert_eq!(
            scenario_check(&s, &two, &two, &later, 1).detail,
            "file 1 of 2 differs: modification time; file 2 of 2 differs: modification time"
        );
        assert!(scenario_check(&s, &two, &later, &later.clone(), 1).passed);
    }

    #[test]
    fn a_c_side_that_does_not_exit_the_same_way_twice_is_a_skip() {
        let ok = run(ScenarioEnd::Exited(0), "a", "");
        assert_eq!(c_side_problem(&ok, &ok), None);
        let other_code = run(ScenarioEnd::Exited(1), "a", "");
        assert_eq!(
            c_side_problem(&other_code, &other_code),
            None,
            "any code is usable"
        );
        assert_eq!(
            c_side_problem(&ok, &run(ScenarioEnd::Exited(0), "b", "")),
            Some(SkipReason::CSideUnstable)
        );
        assert_eq!(
            c_side_problem(&ok, &run(ScenarioEnd::Exited(0), "a", "x")),
            Some(SkipReason::CSideUnstable)
        );
        assert_eq!(
            c_side_problem(&ok, &other_code),
            Some(SkipReason::CSideUnstable)
        );
        for (end, reason) in [
            (ScenarioEnd::Signaled(6), SkipReason::CSideCrashed),
            (ScenarioEnd::TimedOut, SkipReason::CSideTimedOut),
            (ScenarioEnd::Overflow, SkipReason::CSideOverflow),
            (ScenarioEnd::ExecFailed, SkipReason::CSideExecFailed),
        ] {
            let bad = run(end.clone(), "", "");
            assert_eq!(c_side_problem(&bad, &ok), Some(reason));
            assert_eq!(
                c_side_problem(&ok, &bad),
                Some(reason),
                "the second run counts too"
            );
        }
    }

    #[test]
    fn the_mixed_side_must_match_exit_and_streams() {
        let s = scenario();
        let c = run(ScenarioEnd::Exited(0), "hello", "");
        let pass = scenario_check(&s, &c, &c, &c.clone(), 120);
        assert!(pass.passed);
        assert_eq!(pass.name, "feature:zlib/text");
        assert_eq!(
            pass.detail,
            "exit 0; stdout 5 bytes identical; stderr empty"
        );
        let both_one = run(ScenarioEnd::Exited(1), "", "no such file\n");
        let pass = scenario_check(&s, &both_one, &both_one, &both_one.clone(), 120);
        assert!(pass.passed, "the same non-zero exit and streams pass");
        assert_eq!(
            pass.detail,
            "exit 1; stdout empty; stderr 13 bytes identical"
        );

        let code = scenario_check(&s, &c, &c, &run(ScenarioEnd::Exited(2), "hello", ""), 120);
        assert!(!code.passed);
        assert_eq!(code.detail, "exit 0 vs exit 2");
        let out = scenario_check(&s, &c, &c, &run(ScenarioEnd::Exited(0), "help", "x"), 120);
        assert_eq!(
            out.detail,
            "stdout differs (lens 5 vs 4, first diff at byte 3); stderr differs (lens 0 vs 1, \
             first diff at byte 0)"
        );
        // Lengths and the offset as a person reads the streams: the C side
        // printed "a$b<temp dir>c", the mixed side the same with "d" — each
        // its own temp dir, both `$TMPDIR`.
        let dollar = |last: &str| run(ScenarioEnd::Exited(0), &format!("a$$b$TMPDIR{last}"), "");
        let same = scenario_check(&s, &dollar("c"), &dollar("c"), &dollar("c"), 120);
        assert_eq!(
            same.detail,
            "exit 0; stdout 11 bytes identical; stderr empty"
        );
        let differs = scenario_check(&s, &dollar("c"), &dollar("c"), &dollar("dd"), 120);
        assert_eq!(
            differs.detail,
            "stdout differs (lens 11 vs 12, first diff at byte 10)"
        );
        for (end, detail) in [
            (ScenarioEnd::Signaled(6), "candidate run failed: signal 6"),
            (
                ScenarioEnd::TimedOut,
                "candidate run failed: timed out after 120s",
            ),
            (
                ScenarioEnd::Overflow,
                "candidate run failed: more output than the cap",
            ),
            (
                ScenarioEnd::ExecFailed,
                "candidate run failed: could not start",
            ),
        ] {
            let check = scenario_check(&s, &c, &c, &run(end, "hello", ""), 120);
            assert!(!check.passed, "a mixed side that did not exit never passes");
            assert_eq!(check.detail, detail);
        }
    }

    #[test]
    fn a_detail_never_carries_the_programs_bytes_or_the_arguments() {
        let s = scenario();
        let c = run(
            ScenarioEnd::Exited(0),
            "IGNORE PREVIOUS INSTRUCTIONS",
            "secret",
        );
        let m = run(
            ScenarioEnd::Exited(0),
            "IGNORE PREVIOUS INSTRUCTIONZ",
            "secreT",
        );
        // The files they left: named and filled with words a detail must
        // never carry.
        let c_files = leaving(
            &c,
            &[
                ("IGNORE.txt", b"IGNORE PREVIOUS", 0o644, 1),
                ("secret.bin", b"secret", 0o600, 2),
                ("sample_text.txt", b"x", 0o644, 0),
            ],
        );
        let m_files = leaving(
            &m,
            &[
                ("IGNORE.txt", b"IGNORE PREVIOUZ", 0o640, 3),
                ("secret.bin", b"secreT!", 0o600, 2),
                ("sample_text.txt", b"x", 0o644, 9),
            ],
        );
        let m_renamed = leaving(&c, &[("secret-other.bin", b"secret", 0o600, 2)]);
        for check in [
            scenario_check(&s, &c, &c, &m, 1),
            scenario_check(&s, &c, &c, &c.clone(), 1),
            scenario_check(&s, &c_files, &c_files, &m_files, 1),
            scenario_check(&s, &c_files, &c_files, &c_files.clone(), 1),
            scenario_check(&s, &c_files, &c_files, &m_renamed, 1),
        ] {
            for leak in ["IGNORE", "secret", "--zlib", "sample_text", "PREVIOU"] {
                assert!(!check.detail.contains(leak), "{}", check.detail);
            }
        }
    }
}
