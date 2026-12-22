//! Design B (docs/ORACLE-HARDENING.md §B.4): the boundary check's
//! orchestration — the builds, the five phases and the verdict check. The pure
//! parts (formats, windows, the generated wrapper) are in [`crate::boundary`];
//! the runtime is the harness-owned C it embeds.
//!
//! Everything runs through the machinery every other check uses: allowlisted
//! `cc` under the tool profile, every built binary confined (a fresh
//! `TMPDIR`, the run profile), every detail scrubbed by the caller. Artifacts
//! live in `migration/build/<unit>/bd/`, recreated on each run.
//!
//! Outcomes, by whose fault they are (§B.R-5, §B.R-6):
//! - the C side — the driver, the unit's C, the interface lines, the
//!   toolchain — cannot be measured: a FAILED check whose detail starts with
//!   [`C_SIDE_LEAD_IN`] (never candidate evidence; `verify` demotes, `bench`
//!   reports a PROBLEM, the migrate judge refuses to feed it to a model);
//! - the Rust touched what the C did not: a failed check with the harness's
//!   own wording (class `oracle`);
//! - the Rust crashed elsewhere: `candidate run failed: …` (class
//!   `crash-timeout`), as for the differential driver.

use crate::boundary::{
    self, apply_learn, categorize, derive_windows, parse_learn, parse_measurement, parse_tight,
    render_probe, render_table, render_wrapper, ArgKind, BoundaryReport, ElemSize, FaultCategory,
    Layout, Measurement, Probe, TightEnd, Windows, WrapperParam, WrapperSym,
};
use crate::confine::{Collected, Confinement, Extras};
use crate::exec::{RunFailure, RunOutput, Runner};
use crate::{cc_outcome, Base, CcInvocation, FileArgs};
use harness_core::error::Error;
use harness_core::verdict::Check;
use harness_core::Unit;
use harness_scan::{parse_interface, InterfaceSig};
use std::path::{Path, PathBuf};

/// Name of the check in verdicts.
pub(crate) const CHECK_NAME: &str = "boundary";

/// Lead-in of every C-side detail (the migrate judge keys on it).
pub(crate) const C_SIDE_LEAD_IN: &str = harness_core::verdict::BOUNDARY_C_SIDE_LEAD_IN;

/// Most bytes of a compiler's stderr quoted in a detail.
const STDERR_CAP: usize = 600;

/// Source text that switches sanitizer instrumentation off for a function
/// or a file: refused in an opted-in unit (§B.R-12, M12).
const INSTRUMENTATION_OPT_OUTS: [&str; 4] = [
    "no_sanitize",
    "disable_sanitizer_instrumentation",
    "#pragma clang attribute",
    "no_instrument_function",
];

/// What the check needs from the verification in progress (canonical paths;
/// the caller validated containment).
pub(crate) struct BoundaryCtx<'a> {
    /// Spawns tools.
    pub runner: &'a Runner,
    /// Runs built binaries.
    pub confined: &'a Confinement<'a>,
    /// The target: each unit `.c` is compiled with its own arguments.
    pub base: &'a Base,
    /// The arguments of the harness-written files that include the unit's
    /// headers (the driver, the wrapper, the prototype probes) and of every
    /// link: the unit's ([`Base::unit_args`]). The guard and tracing-probe
    /// runtimes never get them: they include nothing of the unit, and a
    /// configuration's `-std=c89`, `-include` or `-D` is the project's, not
    /// theirs.
    pub unit_args: &'a FileArgs,
    /// The unit's headers (its include closure), for the wrapper's includes.
    pub headers: &'a [PathBuf],
    /// The unit's `.c` files.
    pub unit_c: &'a [PathBuf],
    /// The validated differential driver.
    pub driver: &'a Path,
    /// The candidate staticlib.
    pub rust_lib: &'a Path,
    /// The pieces the unit calls, as the program stands
    /// (docs/BEYOND-LEAVES-DESIGN.md §2): C files, compiled here as the
    /// unit's own are, and staticlibs; every link takes them.
    pub deps: &'a [PathBuf],
    /// The unit build dir (`bd/` is created inside it).
    pub build: &'a Path,
    /// The unit (interface lines, symbols).
    pub unit: &'a Unit,
}

/// A failed check on the C side.
fn c_side(reason: String) -> Check {
    Check {
        name: CHECK_NAME.into(),
        passed: false,
        detail: format!("{C_SIDE_LEAD_IN}{reason}"),
    }
}

/// A failed check indicting the candidate.
fn red(detail: String) -> Check {
    Check {
        name: CHECK_NAME.into(),
        passed: false,
        detail,
    }
}

/// Compiler stderr, capped, for a detail: the cut lands on a line or word
/// boundary so that no partial machine path survives the scrubber.
fn cap(stderr: &str) -> String {
    let clean: String = stderr.chars().filter(|c| *c != '\r').collect();
    if clean.len() <= STDERR_CAP {
        return clean;
    }
    let mut cut = STDERR_CAP;
    while !clean.is_char_boundary(cut) {
        cut -= 1;
    }
    let head = &clean[..cut];
    let boundary = head.rfind('\n').max(head.rfind(' ')).unwrap_or(0);
    format!("{} [truncated]", head[..boundary].trim_end())
}

/// Run the check. `Err` is reserved for harness faults (a path that cannot
/// be written, a tool that cannot run); every outcome about the unit, the
/// driver or the candidate is a [`Check`]. The report (per-parameter figures)
/// exists once the windows do — after phase L — whatever the outcome.
pub(crate) fn run(ctx: &BoundaryCtx<'_>) -> Result<(Check, Option<BoundaryReport>), Error> {
    let mut report = None;
    let check = run_inner(ctx, &mut report)?;
    Ok((check, report))
}

fn run_inner(ctx: &BoundaryCtx<'_>, report: &mut Option<BoundaryReport>) -> Result<Check, Error> {
    // 1. Interfaces: every plan symbol exactly once, every line parseable.
    let mut sigs: Vec<(InterfaceSig, &str)> = Vec::new();
    for line in &ctx.unit.interface {
        match parse_interface(line) {
            Ok(sig) => {
                if !ctx.unit.symbols.contains(&sig.symbol) {
                    return Ok(c_side(format!(
                        "an interface line declares `{}`, which is not one of the unit's symbols",
                        sig.symbol
                    )));
                }
                if sigs.iter().any(|(s, _)| s.symbol == sig.symbol) {
                    return Ok(c_side(format!(
                        "two interface lines declare `{}`",
                        sig.symbol
                    )));
                }
                sigs.push((sig, line.as_str()));
            }
            Err(why) => {
                return Ok(c_side(format!(
                    "an interface line cannot be used for the call wrapper: {why}"
                )))
            }
        }
    }
    for sym in &ctx.unit.symbols {
        if !sigs.iter().any(|(s, _)| &s.symbol == sym) {
            return Ok(c_side(format!("no interface line declares `{sym}`")));
        }
    }

    // 2. A fresh bd/ with the runtime, the probe and (soon) the wrapper.
    let bd = ctx.build.join("bd");
    if bd.exists() {
        std::fs::remove_dir_all(&bd).map_err(|e| Error::io(&bd, e))?;
    }
    std::fs::create_dir_all(&bd).map_err(|e| Error::io(&bd, e))?;
    let bd = bd.canonicalize().map_err(|e| Error::io(&bd, e))?;
    if !bd.starts_with(ctx.build) {
        return Err(Error::Invariant(
            "the boundary build dir escaped the unit build dir".into(),
        ));
    }
    let write = |name: &str, text: &str| -> Result<PathBuf, Error> {
        let path = bd.join(name);
        std::fs::write(&path, text).map_err(|e| Error::io(&path, e))?;
        Ok(path)
    };
    write(boundary::GUARD_INTERNAL_H_NAME, boundary::GUARD_INTERNAL_H)?;
    let guard_c = write(boundary::GUARD_C_NAME, boundary::GUARD_C)?;
    let probe_c = write(boundary::PROBE_C_NAME, boundary::PROBE_C)?;
    // `bd/` first (the guard's own header), then the unit's arguments.
    let harness_args = ctx.unit_args.with_first(bd.clone());
    // The harness's own runtimes: their own folder only, as the features
    // map's probe runtime is built.
    let runtime_args = FileArgs::includes(vec![bd.clone()]);
    let mut header_includes: Vec<String> = Vec::new();
    for h in ctx.headers {
        let text = h.display().to_string();
        if text.contains(['"', '\\']) || !text.bytes().all(|b| (0x20..0x7f).contains(&b)) {
            return Ok(c_side(
                "a unit header's path contains a character an #include cannot carry".into(),
            ));
        }
        header_includes.push(format!("\"{text}\""));
    }

    let cc_with = |args: &FileArgs,
                   out: &Path,
                   inputs: &[PathBuf],
                   cflags: &[&str]|
     -> Result<Result<(), String>, Error> {
        let cflags: Vec<String> = cflags.iter().map(|s| (*s).to_string()).collect();
        cc_outcome(
            ctx.runner,
            &CcInvocation {
                args,
                cflags: &cflags,
                quiet: true,
                out,
                inputs,
                libs: &[],
            },
        )
    };
    // The harness's files that include the unit's headers, and every link.
    let cc = |out: &Path, inputs: &[PathBuf], cflags: &[&str]| {
        cc_with(&harness_args, out, inputs, cflags)
    };
    // The guard and tracing-probe runtimes.
    let runtime_cc = |out: &Path, inputs: &[PathBuf], cflags: &[&str]| {
        cc_with(&runtime_args, out, inputs, cflags)
    };

    // 3. Classification: the symbol's prototype must compile on its own
    //    (else the unit's headers do not declare its types: not applicable);
    //    syntactic data pointers as they are; every other non-function-pointer
    //    parameter probed with the compiler (§B.R-9).
    let mut syms: Vec<WrapperSym<'_>> = Vec::new();
    for (i, (sig, line)) in sigs.iter().enumerate() {
        let probe_sym = WrapperSym {
            sig,
            line,
            params: Vec::new(),
        };
        let probe = |k: usize, which: Probe, flags: &[&str]| -> Result<bool, Error> {
            let tag = match which {
                Probe::Baseline => "base",
                Probe::IsNotPointer => "ptr",
                Probe::PointeeComplete => "elem",
            };
            let src = write(
                &format!("probe_{i}_{k}_{tag}.c"),
                &render_probe(&header_includes, &probe_sym, k, which),
            )?;
            Ok(cc(
                &bd.join(format!("probe_{i}_{k}_{tag}.o")),
                std::slice::from_ref(&src),
                flags,
            )?
            .is_ok())
        };
        if !probe(0, Probe::Baseline, &["-O0", "-c"])? {
            return Ok(c_side(format!(
                "the prototype of `{}` does not compile against the unit's headers (a type the \
                 headers do not declare): the call wrapper cannot be generated",
                sig.symbol
            )));
        }
        let mut params = Vec::new();
        for (k, p) in sig.params.iter().enumerate() {
            if p.function_pointer {
                continue;
            }
            // A pointer type makes the static assertion fail.
            let is_pointer = p.data_pointer || !probe(k, Probe::IsNotPointer, &["-O0", "-c"])?;
            if !is_pointer {
                continue;
            }
            let complete = probe(
                k,
                Probe::PointeeComplete,
                &["-O0", "-c", "-Werror=pointer-arith"],
            )?;
            params.push(WrapperParam {
                index: k as u32,
                elem: if complete {
                    ElemSize::SizeofPointee
                } else {
                    ElemSize::One
                },
            });
        }
        syms.push(WrapperSym { sig, line, params });
    }
    if syms.iter().all(|s| s.params.is_empty()) {
        return Ok(c_side(
            "no data-pointer parameter: nothing for the boundary check to guard".into(),
        ));
    }
    let params_per_sym: Vec<Vec<u32>> = syms
        .iter()
        .map(|s| s.params.iter().map(|p| p.index).collect())
        .collect();
    let wrapper_c = write(
        boundary::WRAPPER_C_NAME,
        &render_wrapper(&header_includes, &syms),
    )?;
    let sig_refs: Vec<&InterfaceSig> = syms.iter().map(|s| s.sig).collect();
    let renames = boundary::rename_flags(&sig_refs);
    let rename_refs: Vec<&str> = renames.iter().map(String::as_str).collect();

    // The unit may not switch its own instrumentation off (M12): the probe
    // proves the toolchain traces; a unit without a load of its own (its
    // pointer goes straight to libc) is legitimate and simply widens.
    for src in ctx.unit_c.iter().chain(ctx.headers.iter()) {
        let text = std::fs::read(src).map_err(|e| Error::io(src, e))?;
        for needle in INSTRUMENTATION_OPT_OUTS {
            if text.windows(needle.len()).any(|w| w == needle.as_bytes()) {
                return Ok(c_side(format!(
                    "the unit's sources disable instrumentation (`{needle}`): its footprint cannot \
                     be measured"
                )));
            }
        }
    }

    // 4. Builds (every failure is the C side's).
    macro_rules! build {
        ($what:expr, $out:expr, $inputs:expr, $flags:expr) => {
            build!(cc; $what, $out, $inputs, $flags)
        };
        ($cc:expr; $what:expr, $out:expr, $inputs:expr, $flags:expr) => {{
            let out: PathBuf = $out;
            match $cc(&out, $inputs, $flags)? {
                Ok(()) => out,
                Err(stderr) => {
                    return Ok(c_side(format!(
                        "{} does not compile: {}",
                        $what,
                        cap(&stderr)
                    )))
                }
            }
        }};
    }
    let rt = build!(
        runtime_cc;
        "the guard runtime",
        bd.join("rt.o"),
        std::slice::from_ref(&guard_c),
        &["-O0", "-c"]
    );
    let rt_measure = build!(
        runtime_cc;
        "the guard runtime (measure)",
        bd.join("rt_measure.o"),
        std::slice::from_ref(&guard_c),
        &["-O0", "-c", boundary::MEASURE_DEFINE]
    );
    let probe_cov = build!(
        runtime_cc;
        "the tracing probe",
        bd.join("probe_cov.o"),
        std::slice::from_ref(&probe_c),
        &["-O0", "-c", boundary::COVERAGE_FLAG]
    );
    let wrap = build!(
        "the generated call wrapper",
        bd.join("wrap.o"),
        std::slice::from_ref(&wrapper_c),
        &["-O0", "-c"]
    );
    // The same switches as every build with the memory checker.
    let switches: Vec<String> = ctx.base.checker.flags().collect();
    let mut drv_flags: Vec<&str> = vec!["-O0", "-c", "-fsanitize=address"];
    drv_flags.extend(switches.iter().map(String::as_str));
    drv_flags.extend(rename_refs.iter().copied());
    let driver_in = [ctx.driver.to_path_buf()];
    let drv_asan = build!(
        "the driver (AddressSanitizer, renamed calls)",
        bd.join("drv_asan.o"),
        &driver_in,
        &drv_flags
    );
    let mut drv_plain_flags: Vec<&str> = vec!["-O0", "-c"];
    drv_plain_flags.extend(rename_refs.iter().copied());
    let drv = build!(
        "the driver (renamed calls)",
        bd.join("drv.o"),
        &driver_in,
        &drv_plain_flags
    );
    let plain_o = build!("the driver", bd.join("plain.o"), &driver_in, &["-O0", "-c"]);
    // The test program's stdout goes line by line in every build of it
    // ([`crate::stdout_by_line`]), compiled as the driver is in that build.
    // Never with the stand-in for signals: this check handles them itself,
    // and a unit whose C does too is refused while it asks for the check
    // ([`harness_core::grants::cannot_move_refusal_in`]).
    let by_line_in = [crate::stdout_by_line::write_into(&bd, false)?];
    let by_line_asan = build!(
        "the harness's stdout file (AddressSanitizer)",
        bd.join("by_line_asan.o"),
        &by_line_in,
        &["-O0", "-c", "-fsanitize=address"]
    );
    let by_line = build!(
        "the harness's stdout file",
        bd.join("by_line.o"),
        &by_line_in,
        &["-O0", "-c"]
    );
    let mut unit_o1 = Vec::new();
    let mut unit_o0 = Vec::new();
    let mut unit_plain = Vec::new();
    for (i, c) in ctx.unit_c.iter().enumerate() {
        let one = std::slice::from_ref(c);
        // The unit's own C: its own arguments, `bd/` first as ever.
        let own = ctx.base.file_args(c)?.with_first(bd.clone());
        let unit_cc =
            |out: &Path, inputs: &[PathBuf], cflags: &[&str]| cc_with(&own, out, inputs, cflags);
        unit_o1.push(build!(
            unit_cc;
            "the unit's C (instrumented, -O1)",
            bd.join(format!("unit_cov_o1_{i}.o")),
            one,
            &["-O1", "-c", boundary::COVERAGE_FLAG]
        ));
        unit_o0.push(build!(
            unit_cc;
            "the unit's C (instrumented, -O0)",
            bd.join(format!("unit_cov_o0_{i}.o")),
            one,
            &["-O0", "-c", boundary::COVERAGE_FLAG]
        ));
        unit_plain.push(build!(
            unit_cc;
            "the unit's C",
            bd.join(format!("unit_{i}.o")),
            one,
            &["-O0", "-c"]
        ));
    }
    // The pieces the unit calls: their C compiled once with its own
    // arguments, their staticlibs as they are; appended to every link.
    let mut dep_links: Vec<PathBuf> = Vec::new();
    for (i, d) in ctx.deps.iter().enumerate() {
        if d.extension().and_then(|e| e.to_str()) == Some("c") {
            let own = ctx.base.file_args(d)?;
            let dep_cc = |out: &Path, inputs: &[PathBuf], cflags: &[&str]| {
                cc_with(&own, out, inputs, cflags)
            };
            dep_links.push(build!(
                dep_cc;
                "a piece it calls or needs",
                bd.join(format!("dep_{i}.o")),
                std::slice::from_ref(d),
                &["-O0", "-c"]
            ));
        } else {
            dep_links.push(d.clone());
        }
    }
    let link = |what: &str,
                out: &str,
                mut inputs: Vec<PathBuf>,
                flags: &[&str]|
     -> Result<Result<PathBuf, Check>, Error> {
        let out_path = bd.join(out);
        inputs.extend(dep_links.iter().cloned());
        Ok(match cc(&out_path, &inputs, flags)? {
            Ok(()) => Ok(out_path),
            Err(stderr) => Err(c_side(format!("{what} does not link: {}", cap(&stderr)))),
        })
    };
    let mut plain_in = vec![plain_o, by_line.clone()];
    plain_in.extend(unit_plain.iter().cloned());
    let plain = match link("the plain driver", "plain", plain_in, &["-O0"])? {
        Ok(p) => p,
        Err(c) => return Ok(c),
    };
    let mut measure_in = vec![drv_asan.clone(), by_line_asan.clone(), wrap.clone()];
    measure_in.extend(unit_o1.iter().cloned());
    measure_in.extend([rt_measure.clone(), probe_cov.clone()]);
    let bd_measure = match link(
        "the measure build",
        "bd_measure",
        measure_in,
        &["-O0", "-fsanitize=address"],
    )? {
        Ok(p) => p,
        Err(c) => return Ok(c),
    };
    let mut measure0_in = vec![drv_asan, by_line_asan, wrap.clone()];
    measure0_in.extend(unit_o0.iter().cloned());
    measure0_in.extend([rt_measure, probe_cov]);
    let bd_measure_o0 = match link(
        "the measure build (-O0)",
        "bd_measure_o0",
        measure0_in,
        &["-O0", "-fsanitize=address"],
    )? {
        Ok(p) => p,
        Err(c) => return Ok(c),
    };
    let mut c_in = vec![drv.clone(), by_line.clone(), wrap.clone()];
    c_in.extend(unit_plain.iter().cloned());
    c_in.push(rt.clone());
    let bd_c = match link("the guarded C build", "bd_c", c_in, &["-O0"])? {
        Ok(p) => p,
        Err(c) => return Ok(c),
    };
    let rs_in = vec![drv, by_line, wrap, ctx.rust_lib.to_path_buf(), rt];
    let bd_rs = match link("the guarded Rust build", "bd_rs", rs_in, &["-O0"])? {
        Ok(p) => p,
        Err(c) => return Ok(c),
    };

    // 5. Phase 0: the plain reference run.
    // Every run of the test program starts in its own empty folder; the
    // guard's record goes to `$TMPDIR` (an absolute path), not to that
    // folder, and the windows table is passed by its absolute path.
    let plain_out = match ctx.confined.run_driver(&plain)? {
        Ok(run) => run.out,
        Err(e) => return Ok(c_side(format!("the driver's plain run failed: {e}"))),
    };

    // A guarded run: mode, optional table, both streams, the out file.
    let guarded = |bin: &Path,
                   mode: &str,
                   table: Option<&Path>|
     -> Result<(Result<RunOutput, RunFailure>, Option<Collected>), Error> {
        let mode_os = std::ffi::OsString::from(mode);
        let mut env: Vec<(&str, &std::ffi::OsStr)> = vec![("RUHARNESS_GUARD", mode_os.as_os_str())];
        let table_os = table.map(|t| t.as_os_str().to_os_string());
        if let Some(t) = &table_os {
            env.push(("RUHARNESS_GUARD_WINDOWS", t.as_os_str()));
        }
        let inputs: Vec<PathBuf> = table.map(Path::to_path_buf).into_iter().collect();
        let (run, collected) = ctx.confined.run_driver_with(
            bin,
            &inputs,
            &Extras {
                env: &env,
                collect: Some((boundary::OUT_FILE, boundary::MAX_OUT_BYTES)),
            },
        )?;
        Ok((run.map(|run| run.out), collected))
    };
    let bytes_of = |c: Option<Collected>| -> Result<Vec<u8>, String> {
        match c {
            Some(Collected::Bytes(b)) => Ok(b),
            Some(Collected::Missing) | None => Err("the run left no record".into()),
            Some(Collected::Invalid) => {
                Err("the run's record is not a regular file within the cap".into())
            }
        }
    };

    // 6. Phase M: measure at -O1, falling back to -O0 when the instrumented
    //    unit's behavior differs from the plain run's.
    let mut measurement: Option<Measurement> = None;
    let mut last_problem = String::new();
    for (bin, level) in [(&bd_measure, "-O1"), (&bd_measure_o0, "-O0")] {
        let (run, rec) = guarded(bin, "measure", None)?;
        match run {
            Ok(out) if out == plain_out => {
                match bytes_of(rec).and_then(|b| parse_measurement(&b, &params_per_sym)) {
                    Ok(m) => {
                        measurement = Some(m);
                        break;
                    }
                    Err(why) => {
                        last_problem =
                            format!("the measure run ({level}) left an unusable record: {why}")
                    }
                }
            }
            Ok(_) => {
                last_problem =
                    format!("the measure run ({level}) prints something else than the plain run")
            }
            Err(e) => last_problem = format!("the measure run ({level}) failed: {e}"),
        }
    }
    let Some(m) = measurement else {
        return Ok(c_side(last_problem));
    };
    if !m.probe {
        return Ok(c_side(
            "load/store tracing is inactive in this toolchain (the probe did not fire)".into(),
        ));
    }
    let mut windows = derive_windows(&m);

    // 7. Phase L: one learn run per layout.
    let table_path = |layout: Layout| bd.join(format!("windows-{}.txt", layout.name()));
    let mut widened = 0usize;
    for layout in Layout::BOTH {
        let table = table_path(layout);
        std::fs::write(&table, render_table(&windows, layout)).map_err(|e| Error::io(&table, e))?;
        let (run, rec) = guarded(&bd_c, &format!("learn-{}", layout.name()), Some(&table))?;
        match run {
            Ok(out) if out == plain_out => {}
            Ok(_) => {
                return Ok(c_side(format!(
                    "the C prints something else under {} guarding",
                    layout.name()
                )))
            }
            Err(e) => {
                return Ok(c_side(format!(
                    "the C failed under {} guarding (learn): {e}",
                    layout.name()
                )))
            }
        }
        let events = match bytes_of(rec).and_then(|b| parse_learn(&b, layout, &windows)) {
            Ok(ev) => ev,
            Err(why) => {
                return Ok(c_side(format!(
                    "the {} learn run left an unusable record: {why}",
                    layout.name()
                )))
            }
        };
        widened += apply_learn(&mut windows, &events);
    }
    *report = Some(boundary::report(&windows, &sigs, m.foreign_stack));

    // 8. Phase C: the C, strictly, in both layouts.
    for layout in Layout::BOTH {
        let table = table_path(layout);
        std::fs::write(&table, render_table(&windows, layout)).map_err(|e| Error::io(&table, e))?;
        let (run, rec) = guarded(&bd_c, layout.name(), Some(&table))?;
        let ok = matches!(&run, Ok(out) if *out == plain_out);
        let ended = matches!(
            bytes_of(rec).and_then(|b| parse_tight(&b, layout, &windows)),
            Ok(TightEnd::Ended)
        );
        if !ok || !ended {
            let why = match run {
                Err(e) => format!("failed: {e}"),
                Ok(_) => "printed something else, or left no clean record".into(),
            };
            return Ok(c_side(format!(
                "the C does not run clean under its own measured windows ({} layout): {why}",
                layout.name()
            )));
        }
    }

    // 9. Phase R: the Rust, strictly, tail then head; the first failing
    //    layout is reported. Nothing here is a harness error: the C ran clean
    //    under the identical runtime, mode and table in phase C, so whatever
    //    the Rust run leaves behind is the candidate's doing.
    for layout in Layout::BOTH {
        let table = table_path(layout);
        let (run, rec) = guarded(&bd_rs, layout.name(), Some(&table))?;
        let end = bytes_of(rec).and_then(|b| parse_tight(&b, layout, &windows));
        let sym_of = |call: u32| {
            windows
                .calls
                .get(call as usize - 1)
                .and_then(|c| sigs.get(c.sym as usize))
                .map_or("?", |(s, _)| s.symbol.as_str())
        };
        match (&run, &end) {
            (Ok(out), Ok(TightEnd::Ended)) if *out == plain_out => continue,
            (Ok(out), Ok(TightEnd::Ended)) => {
                return Ok(crate::run_diff_check(CHECK_NAME, &plain_out, out));
            }
            (_, Ok(TightEnd::Fault(call, obj, byte))) => {
                return Ok(red(describe_fault(
                    &windows, &sigs, *call, *obj, *byte, layout,
                )));
            }
            (_, Ok(TightEnd::Stale(call, from, obj, _))) => {
                return Ok(red(describe_stale(
                    &windows, &sigs, *call, *from, *obj, layout,
                )));
            }
            (_, Ok(TightEnd::Exited(call))) => {
                return Ok(red(format!(
                    "candidate run failed: the Rust ended the process inside call {call} of {}, \
                     which the C never does ({} layout)",
                    sym_of(*call),
                    layout.name()
                )));
            }
            (_, Ok(TightEnd::Tamper(what))) => {
                return Ok(red(format!(
                    "the guard was tampered with ({what}): the candidate altered how memory faults \
                     are delivered or which pages are guarded instead of staying inside the C's \
                     footprint ({} layout)",
                    layout.name()
                )));
            }
            (_, Ok(TightEnd::Diverged(what))) => {
                return Ok(red(format!(
                    "the Rust changed the driver's control flow ({what}): a different call or \
                     argument sequence than the C produced ({} layout)",
                    layout.name()
                )));
            }
            (_, Ok(TightEnd::Error(reason))) => {
                return Ok(red(format!(
                    "candidate run failed: the guard runtime stopped the run ({reason}; {} layout)",
                    layout.name()
                )));
            }
            (Err(e), _) => {
                return Ok(red(format!("candidate run failed: {e}")));
            }
            (Ok(_), Err(why)) => {
                return Ok(red(format!(
                    "the guard record was altered ({why}; {} layout)",
                    layout.name()
                )));
            }
        }
    }

    // 10. Green: what was proven, in numbers, and every widened object by
    //     name (§B.R-4).
    let calls = windows.calls.len();
    let objects: usize = windows.calls.iter().map(|c| c.objs.len()).sum();
    let untouched = windows
        .calls
        .iter()
        .flat_map(|c| &c.objs)
        .filter(|o| o.lo == o.hi)
        .count();
    let partial = windows
        .calls
        .iter()
        .flat_map(|c| &c.objs)
        .filter(|o| o.lo < o.hi && (o.hi - o.lo) < o.count())
        .count();
    let unshadowed = windows
        .calls
        .iter()
        .flat_map(|c| &c.args)
        .filter(|a| a.kind == ArgKind::Pass)
        .count();
    let mut detail = format!(
        "Rust stays inside the C's footprint: {calls} call(s), {objects} guarded object(s) \
         ({untouched} untouched by the C, {partial} partially touched, {widened} widened), \
         {unshadowed} argument(s) unshadowed; tail and head layouts clean"
    );
    if let Some(rep) = report.as_ref() {
        if !rep.widened_objects.is_empty() {
            let shown: Vec<&str> = rep
                .widened_objects
                .iter()
                .take(MAX_WIDENED_NAMED)
                .map(String::as_str)
                .collect();
            detail.push_str(&format!(
                "; widened (object-level only): {}",
                shown.join(", ")
            ));
            if rep.widened_objects.len() > MAX_WIDENED_NAMED {
                detail.push_str(&format!(
                    " +{} more",
                    rep.widened_objects.len() - MAX_WIDENED_NAMED
                ));
            }
        }
    }
    if let Some(n) = m.foreign_stack {
        detail.push_str(&format!(
            "; note: in call {n} the C reads the driver's stack through a pointer field (unchecked)"
        ));
    }
    Ok(Check {
        name: CHECK_NAME.into(),
        passed: true,
        detail,
    })
}

/// Most widened objects named in a green detail.
const MAX_WIDENED_NAMED: usize = 6;

/// The harness's own description of a retained pointer (§B.R-6): the earlier
/// call's symbol and parameter, never a byte.
fn describe_stale(
    w: &Windows,
    sigs: &[(InterfaceSig, &str)],
    call: u32,
    from: u32,
    obj: u32,
    layout: Layout,
) -> String {
    let (sym, param) = w
        .calls
        .get(from as usize - 1)
        .and_then(|c| {
            let (s, _) = sigs.get(c.sym as usize)?;
            let param = c
                .args
                .iter()
                .find(|a| matches!(a.kind, ArgKind::Obj { obj: j, .. } if j == obj))
                .and_then(|a| s.params.get(a.param as usize))
                .map_or_else(|| format!("object {obj}"), |p| format!("`{}`", p.name));
            Some((s.symbol.clone(), param))
        })
        .unwrap_or_else(|| ("?".into(), format!("object {obj}")));
    format!(
        "in call {call}, the Rust touched the object passed as {param} to call {from} of {sym}, \
         which no longer exists: a pointer retained across calls ({} layout)",
        layout.name()
    )
}

/// The harness's own description of a fault (§B.R-6): category, window,
/// call, symbol and parameter — never an address, never the raw element.
fn describe_fault(
    w: &Windows,
    sigs: &[(InterfaceSig, &str)],
    call: u32,
    obj: u32,
    byte: i64,
    layout: Layout,
) -> String {
    let Some(c) = (call as usize).checked_sub(1).and_then(|i| w.calls.get(i)) else {
        return format!("the Rust touched memory outside the C's footprint (call {call})");
    };
    let sym = sigs
        .get(c.sym as usize)
        .map_or("?", |(s, _)| s.symbol.as_str());
    let param = c
        .args
        .iter()
        .find(|a| matches!(a.kind, ArgKind::Obj { obj: j, .. } if j == obj))
        .and_then(|a| {
            sigs.get(c.sym as usize)
                .and_then(|(s, _)| s.params.get(a.param as usize))
        })
        .map_or_else(|| format!("object {obj}"), |p| format!("`{}`", p.name));
    let Some(win) = c.objs.get(obj as usize) else {
        return format!("the Rust touched memory outside the C's footprint (call {call} of {sym})");
    };
    let category = match categorize(win, byte) {
        FaultCategory::Untouched => "the C does not touch it in that call".to_string(),
        FaultCategory::Below => format!("below the C's window (elements [{}, {}))", win.lo, win.hi),
        FaultCategory::Above => format!("above the C's window (elements [{}, {}))", win.lo, win.hi),
    };
    let widened = if win.widened {
        " [window widened to the whole object by an access the measurement did not trace]"
    } else {
        ""
    };
    format!(
        "in call {call} of {sym}, the Rust touched the object passed as {param} ({} x {} bytes) \
         {category}{widened}; {} layout. Touch only what the C touches on the same call: convert a \
         pointer to a reference or slice only on the path where the C dereferences it, or read \
         through an accessor at exactly the indices the C reads",
        win.count(),
        win.elem,
        layout.name()
    )
}
