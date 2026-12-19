#!/usr/bin/env python3
"""Scale probe: how RuHarness's steps grow with the size of a C program.

What it is for
    Everything RuHarness has proven ran on programs of 33 C files or fewer.
    This script writes a made-up C program of N files that really compiles
    and runs, and, because it knows every function it wrote, it also writes
    each piece's C test program and its Rust translation. It answers the
    tool's `external` hand-off itself (the request file is written, the
    script puts the answer beside it, the same command is run again), so the
    whole journey runs with no model and no download, and every command is
    timed. What comes out is how each step's seconds, and the disk, grow with
    the number of files and with the number of pieces already accepted.

How to run it (from the repository's top folder)
    CARGO_BUILD_JOBS=4 nice -n 15 cargo build --release -p harness-cli
    mkdir -p target/scale-probe/bin && cp target/release/harness target/scale-probe/bin/
    nice -n 5 python3 -I devtools/scale-probe/probe.py \
        --harness target/scale-probe/bin/harness --n 30 --out target/scale-probe/n30

    --n N          how many function files (main.c comes on top: N + 1 C files)
    --out DIR      the run's folder: DIR/project is the made-up program,
                   DIR/results.jsonl one line per command, DIR/summary.txt
    --stages-only  stop after the plan and `state status` (no piece migrated)
    --max-pieces K migrate at most K pieces in the plan's order
    --no-main      do not migrate the piece holding `main` nor export
    --seed S       the generator's seed (default 1); same N and seed, same project
    --summary-only print the summary of an earlier run's results and stop
    --with-run     move the pieces with `harness run` in place of the script's
                   own loop: run it, answer every question it left waiting,
                   run it again, until it ends; it goes on by itself to the
                   check on many real inputs and the export (`--to`)

    Both ways end by writing DIR/accepted.txt, the pieces in Rust and
    accepted, one per line, so two runs can be compared.

    The adoption file (which folders this computer trusts) is kept inside DIR,
    never in the home folder. The sandbox stays on: the script never passes
    --allow-unsandboxed. Standard library only; run it with `python3 -I`.
"""

import argparse
import json
import os
import random
import re
import shutil
import subprocess
import sys
import time
import tomllib

MODEL = "scale-probe-script"
TOOL = "t-main"
STRUCT_EVERY = 9  # every ninth file holds a second function taking a struct pointer


# ---------------------------------------------------------------------------
# The made-up program
# ---------------------------------------------------------------------------

def fname(k):
    return "fn_%04d" % k


def make_functions(n, seed):
    """Every function as a small description both languages are written from."""
    rng = random.Random(seed * 1000003 + n)
    funcs = []
    uncalled = set()
    for k in range(1, n + 1):
        ncalls = rng.choice([0, 1, 1, 2, 2, 2, 3, 3]) if k > 1 else 0
        callees = []
        # Prefer an earlier function nobody calls yet (keeps the roots few),
        # mostly near ones, sometimes far ones: chains form.
        near_uncalled = sorted((j for j in uncalled if k - j <= 6), reverse=True)
        for _ in range(ncalls):
            if near_uncalled and rng.random() < 0.8:
                j = near_uncalled.pop(0)
            elif rng.random() < 0.8:
                j = max(1, k - rng.randint(1, 5))
            else:
                j = rng.randint(1, k - 1)
            if j not in callees:
                callees.append(j)
        for j in callees:
            uncalled.discard(j)
        uncalled.add(k)
        ops = []
        for _ in range(rng.randint(2, 3)):
            kind = rng.choice(["mix", "mix", "array", "wide", "branch"])
            if kind == "mix":
                r = rng.randint(1, 31)
                ops.append(("mix", rng.randint(3, 7), rng.randrange(1, 1 << 32) | 1, r))
            elif kind == "array":
                ops.append(("array", rng.randrange(1, 1 << 32) | 1))
            elif kind == "wide":
                ops.append(("wide", rng.randrange(1, 1 << 64) | 1))
            else:
                ops.append(("branch", rng.randint(1, 9)))
        consts = [rng.randrange(0, 1 << 32) for _ in range(3)]
        funcs.append({
            "k": k,
            "callees": callees,
            "ops": ops,
            "seed": rng.randrange(0, 1 << 32),
            "consts": consts,
            "struct": k % STRUCT_EVERY == 0,
            "smul": rng.randrange(1, 1 << 32) | 1,
            "fin": rng.randint(7, 19),
        })
    roots = sorted(uncalled)
    return funcs, roots


def c_function(f):
    k = f["k"]
    name = fname(k)
    out = ['#include <stdint.h>', '#include "prog.h"', ""]
    if f["struct"]:
        out += [
            "void %s_step(struct acc *s, uint32_t v)" % name,
            "{",
            "    s->a = s->a * %uu + v;" % f["smul"],
            "    s->b ^= (s->a >> 7u) + s->n;",
            "    s->n += 1u;",
            "}",
            "",
        ]
    out += ["uint32_t %s(uint32_t x, uint32_t d)" % name, "{",
            "    uint32_t acc = %uu;" % f["seed"], "    uint32_t i;"]
    if any(op[0] == "array" for op in f["ops"]):
        out.append("    uint32_t a[8];")
    if f["struct"]:
        out.append("    struct acc s;")
    for op in f["ops"]:
        if op[0] == "mix":
            _, n_iter, m, r = op
            out += [
                "    for (i = 0u; i < %du; i++) {" % n_iter,
                "        acc = (acc ^ (x + i)) * %uu + ((acc << %du) | (acc >> %du));" % (m, r, 32 - r),
                "    }",
            ]
        elif op[0] == "array":
            m = op[1]
            out += [
                "    for (i = 0u; i < 8u; i++) {",
                "        a[i] = (x ^ (i * %uu)) + acc;" % m,
                "    }",
                "    for (i = 1u; i < 8u; i++) {",
                "        if (a[i - 1u] > a[i]) {",
                "            uint32_t t = a[i];",
                "            a[i] = a[i - 1u];",
                "            a[i - 1u] = t;",
                "        }",
                "        a[i] += a[i - 1u] >> 3u;",
                "    }",
                "    for (i = 0u; i < 8u; i++) {",
                "        acc = acc * 33u + a[i];",
                "    }",
            ]
        elif op[0] == "wide":
            out += [
                "    {",
                "        uint64_t t = (uint64_t)acc * %uull + x;" % op[1],
                "        acc = (uint32_t)(t >> 32u) ^ (uint32_t)t;",
                "    }",
            ]
        else:
            out += [
                "    if ((acc & 1u) != 0u) {",
                "        acc = acc * 3u + %du;" % op[1],
                "    } else {",
                "        acc = acc >> 1u;",
                "    }",
            ]
    if f["struct"]:
        out += [
            "    s.a = x;",
            "    s.b = acc;",
            "    s.n = 0u;",
            "    for (i = 0u; i < 4u; i++) {",
            "        %s_step(&s, acc + i);" % name,
            "    }",
            "    acc = s.a ^ s.b ^ s.n;",
        ]
    if f["callees"]:
        out.append("    if (d > 0u) {")
        for idx, j in enumerate(f["callees"]):
            c = f["consts"][idx]
            if idx % 2 == 0:
                out.append("        acc ^= %s(acc + x, d - 1u);" % fname(j))
            else:
                out.append("        acc += %s(acc ^ %uu, d - 1u);" % (fname(j), c))
        out.append("    }")
    out += ["    return acc ^ (acc >> %du);" % f["fin"], "}", ""]
    return "\n".join(out)


def rust_logic(f):
    k = f["k"]
    name = fname(k)
    out = []
    if f["struct"]:
        out += [
            "/// `struct acc` of prog.h.",
            "#[repr(C)]",
            "pub struct Acc {",
            "    pub a: u32,",
            "    pub b: u32,",
            "    pub n: u32,",
            "}",
            "",
            "pub fn %s_step(s: &mut Acc, v: u32) {" % name,
            "    s.a = s.a.wrapping_mul(%d).wrapping_add(v);" % f["smul"],
            "    s.b ^= (s.a >> 7).wrapping_add(s.n);",
            "    s.n = s.n.wrapping_add(1);",
            "}",
            "",
        ]
    params = "x: u32, d: u32"
    if f["callees"]:
        params += ", calls: &[&dyn Fn(u32, u32) -> u32]"
    out += ["pub fn %s(%s) -> u32 {" % (name, params), "    let mut acc: u32 = %d;" % f["seed"]]
    if not f["callees"]:
        out.append("    let _ = d;")
    for op in f["ops"]:
        if op[0] == "mix":
            _, n_iter, m, r = op
            out += [
                "    for i in 0u32..%d {" % n_iter,
                "        acc = (acc ^ x.wrapping_add(i)).wrapping_mul(%d).wrapping_add((acc << %d) | (acc >> %d));" % (m, r, 32 - r),
                "    }",
            ]
        elif op[0] == "array":
            out += [
                "    let mut a = [0u32; 8];",
                "    for i in 0u32..8 {",
                "        a[i as usize] = (x ^ i.wrapping_mul(%d)).wrapping_add(acc);" % op[1],
                "    }",
                "    for i in 1usize..8 {",
                "        if a[i - 1] > a[i] {",
                "            a.swap(i - 1, i);",
                "        }",
                "        a[i] = a[i].wrapping_add(a[i - 1] >> 3);",
                "    }",
                "    for v in a.iter() {",
                "        acc = acc.wrapping_mul(33).wrapping_add(*v);",
                "    }",
            ]
        elif op[0] == "wide":
            out += [
                "    {",
                "        let t = (acc as u64).wrapping_mul(%d).wrapping_add(x as u64);" % op[1],
                "        acc = ((t >> 32) as u32) ^ (t as u32);",
                "    }",
            ]
        else:
            out += [
                "    if (acc & 1) != 0 {",
                "        acc = acc.wrapping_mul(3).wrapping_add(%d);" % op[1],
                "    } else {",
                "        acc >>= 1;",
                "    }",
            ]
    if f["struct"]:
        out += [
            "    let mut s = Acc { a: x, b: acc, n: 0 };",
            "    for i in 0u32..4 {",
            "        %s_step(&mut s, acc.wrapping_add(i));" % name,
            "    }",
            "    acc = s.a ^ s.b ^ s.n;",
        ]
    if f["callees"]:
        out.append("    if d > 0 {")
        for idx, _j in enumerate(f["callees"]):
            c = f["consts"][idx]
            if idx % 2 == 0:
                out.append("        acc ^= calls[%d](acc.wrapping_add(x), d - 1);" % idx)
            else:
                out.append("        acc = acc.wrapping_add(calls[%d](acc ^ %d, d - 1));" % (idx, c))
        out.append("    }")
    out += ["    acc ^ (acc >> %d)" % f["fin"], "}", ""]
    return "\n".join(out)


def rust_ffi(f):
    k = f["k"]
    name = fname(k)
    out = []
    if f["callees"]:
        out.append('extern "C" {')
        for j in f["callees"]:
            out.append("    fn %s(x: u32, d: u32) -> u32;" % fname(j))
        out += ["}", ""]
    if f["struct"]:
        out += [
            "/// # Safety",
            "/// `s` points to a valid `struct acc`.",
            "#[no_mangle]",
            "pub unsafe extern \"C\" fn %s_step(s: *mut crate::logic::Acc, v: u32) {" % name,
            "    crate::logic::%s_step(&mut *s, v)" % name,
            "}",
            "",
        ]
    out += ["#[no_mangle]", "pub unsafe extern \"C\" fn %s(x: u32, d: u32) -> u32 {" % name]
    if f["callees"]:
        closures = ", ".join("&|a: u32, b: u32| %s(a, b)" % fname(j) for j in f["callees"])
        out.append("    crate::logic::%s(x, d, &[%s])" % (name, closures))
    else:
        out.append("    crate::logic::%s(x, d)" % name)
    out += ["}", ""]
    return "\n".join(out)


DRIVER_INPUTS = [0, 1, 2, 3, 7, 100, 255, 65535, 0x80000000, 0xFFFFFFFF, 12345, 0xDEADBEEF]


def c_driver(f):
    name = fname(f["k"])
    out = ["#include <stdio.h>", "#include <stdint.h>", ""]
    if f["struct"]:
        out += ["struct acc {", "    uint32_t a;", "    uint32_t b;", "    uint32_t n;", "};",
                "void %s_step(struct acc *s, uint32_t v);" % name]
    out += ["uint32_t %s(uint32_t x, uint32_t d);" % name, "",
            "static const uint32_t xs[%d] = {%s};" % (
                len(DRIVER_INPUTS), ", ".join("%uu" % v for v in DRIVER_INPUTS)),
            "", "int main(void)", "{", "    unsigned i;", "    unsigned d;"]
    out += [
        "    for (d = 0u; d < 4u; d++) {",
        "        for (i = 0u; i < %du; i++) {" % len(DRIVER_INPUTS),
        '            printf("%s(%%u, %%u) = %%u\\n", (unsigned)xs[i], d, (unsigned)%s(xs[i], d));' % (name, name),
        "        }",
        "    }",
    ]
    if f["struct"]:
        out += [
            "    {",
            "        struct acc s;",
            "        s.a = 1u;",
            "        s.b = 2u;",
            "        s.n = 0u;",
            "        for (i = 0u; i < %du; i++) {" % len(DRIVER_INPUTS),
            "            %s_step(&s, xs[i]);" % name,
            '            printf("step %u: a=%u b=%u n=%u\\n", i, (unsigned)s.a, (unsigned)s.b, (unsigned)s.n);',
            "        }",
            "    }",
        ]
    out += ["    return 0;", "}", ""]
    return "\n".join(out)


MAIN_DEPTH = 4


def c_main(roots):
    out = ["#include <stdio.h>", "#include <stdint.h>", '#include "prog.h"', "",
           "int main(int argc, char **argv)", "{",
           "    uint32_t seed = 2166136261u;", "    int k;", "    int c;", "",
           "    for (k = 1; k < argc; k++) {",
           '        FILE *f = fopen(argv[k], "rb");',
           "        if (f != NULL) {",
           "            while ((c = fgetc(f)) != EOF) {",
           "                seed = (seed ^ (uint32_t)c) * 16777619u;",
           "            }",
           "            fclose(f);",
           "        } else {",
           "            const unsigned char *p = (const unsigned char *)argv[k];",
           "            while (*p != 0u) {",
           "                seed = (seed ^ (uint32_t)*p) * 16777619u;",
           "                p++;",
           "            }",
           "        }",
           "        seed = seed * 31u + 7u;",
           "    }",
           "    if (argc < 2) {",
           "        while ((c = getchar()) != EOF) {",
           "            seed = (seed ^ (uint32_t)c) * 16777619u;",
           "        }",
           "    }",
           '    printf("seed %u\\n", (unsigned)seed);']
    for j in roots:
        out.append('    printf("%s %%u\\n", (unsigned)%s(seed, %du));' % (fname(j), fname(j), MAIN_DEPTH))
    out += ["    return 0;", "}", ""]
    return "\n".join(out)


def rust_main_logic(roots):
    out = ["use std::io::{Read, Write};", "use std::os::unix::ffi::OsStrExt;", "",
           "fn mix(seed: u32, bytes: &[u8]) -> u32 {",
           "    let mut s = seed;",
           "    for b in bytes {",
           "        s = (s ^ (*b as u32)).wrapping_mul(16777619);",
           "    }",
           "    s",
           "}", "",
           "pub fn run(args: &[Vec<u8>], roots: &[&dyn Fn(u32, u32) -> u32]) -> i32 {",
           "    let mut seed: u32 = 2166136261;",
           "    for arg in args {",
           "        let path = std::path::Path::new(std::ffi::OsStr::from_bytes(arg));",
           "        match std::fs::read(path) {",
           "            Ok(bytes) => seed = mix(seed, &bytes),",
           "            Err(_) => seed = mix(seed, arg),",
           "        }",
           "        seed = seed.wrapping_mul(31).wrapping_add(7);",
           "    }",
           "    if args.is_empty() {",
           "        let mut input = Vec::new();",
           "        let _ = std::io::stdin().read_to_end(&mut input);",
           "        seed = mix(seed, &input);",
           "    }",
           "    let mut text = String::new();",
           '    text.push_str(&format!("seed {}\\n", seed));',
           "    let names: [&str; %d] = [%s];" % (len(roots), ", ".join('"%s"' % fname(j) for j in roots)),
           "    for (name, f) in names.iter().zip(roots.iter()) {",
           '        text.push_str(&format!("{} {}\\n", name, f(seed, %d)));' % MAIN_DEPTH,
           "    }",
           "    let mut out = std::io::stdout();",
           "    let _ = out.write_all(text.as_bytes());",
           "    let _ = out.flush();",
           "    0",
           "}", ""]
    return "\n".join(out)


def rust_main_ffi(roots):
    out = ["use std::ffi::{c_char, c_int, CStr};", "", 'extern "C" {']
    for j in roots:
        out.append("    fn %s(x: u32, d: u32) -> u32;" % fname(j))
    out += ["}", "",
            "#[no_mangle]",
            "pub unsafe extern \"C\" fn main(argc: c_int, argv: *mut *mut c_char) -> c_int {",
            "    let mut args: Vec<Vec<u8>> = Vec::new();",
            "    for k in 1..(argc as isize) {",
            "        args.push(CStr::from_ptr(*argv.offset(k)).to_bytes().to_vec());",
            "    }",
            "    crate::logic::run(&args, &[%s])" % ", ".join(
                "&|a: u32, b: u32| %s(a, b)" % fname(j) for j in roots),
            "}", ""]
    return "\n".join(out)


def write_project(proj, n, seed):
    funcs, roots = make_functions(n, seed)
    if os.path.exists(proj):
        shutil.rmtree(proj)
    os.makedirs(proj)
    hdr = ["#ifndef PROG_H", "#define PROG_H", "", "#include <stdint.h>", "",
           "struct acc {", "    uint32_t a;", "    uint32_t b;", "    uint32_t n;", "};", ""]
    for f in funcs:
        hdr.append("uint32_t %s(uint32_t x, uint32_t d);" % fname(f["k"]))
        if f["struct"]:
            hdr.append("void %s_step(struct acc *s, uint32_t v);" % fname(f["k"]))
    hdr += ["", "#endif", ""]
    with open(os.path.join(proj, "prog.h"), "w") as fh:
        fh.write("\n".join(hdr))
    for f in funcs:
        with open(os.path.join(proj, "f%04d.c" % f["k"]), "w") as fh:
            fh.write(c_function(f))
    with open(os.path.join(proj, "main.c"), "w") as fh:
        fh.write(c_main(roots))
    return funcs, roots


def build_check(proj, outdir):
    """`cc *.c` builds it and it runs: the program is real."""
    exe = os.path.join(outdir, "prog-check")
    files = sorted(p for p in os.listdir(proj) if p.endswith(".c"))
    r = subprocess.run(["cc", "-O1", "-o", exe] + files, cwd=proj, capture_output=True, text=True)
    if r.returncode != 0:
        raise SystemExit("probe: the made-up program does not build:\n" + r.stderr[-2000:])
    r = subprocess.run([exe, "12", "34"], capture_output=True, text=True, timeout=60)
    if r.returncode != 0:
        raise SystemExit("probe: the made-up program does not run: exit %d" % r.returncode)
    return r.stdout.count("\n")


# ---------------------------------------------------------------------------
# Running the tool, timing it
# ---------------------------------------------------------------------------

TOOK_RE = re.compile(r"took ([0-9.]+) s(?::(.*))?$")
PART_RE = re.compile(r"\s*(.+?) ([0-9.]+) s\s*$")
AWAIT_RE = re.compile(r"awaiting response: (\S+?\.response\.json)")


class Runner:
    def __init__(self, harness, proj, outdir):
        self.harness = os.path.abspath(harness)
        self.proj = proj
        self.outdir = outdir
        self.results = open(os.path.join(outdir, "results.jsonl"), "a")
        self.env = dict(os.environ)
        self.env["RUHARNESS_ADOPTED"] = os.path.join(outdir, "adopted.toml")
        self.accepted = 0

    def run(self, step, args, piece=None, order=None, timeout=3600):
        t0 = time.monotonic()
        try:
            p = subprocess.run([self.harness] + args, cwd=self.proj, env=self.env,
                               capture_output=True, text=True, timeout=timeout)
            code, out, err = p.returncode, p.stdout, p.stderr
        except subprocess.TimeoutExpired as e:
            code = "timeout"
            out = (e.stdout or b"").decode("utf-8", "replace") if isinstance(e.stdout, bytes) else (e.stdout or "")
            err = (e.stderr or b"").decode("utf-8", "replace") if isinstance(e.stderr, bytes) else (e.stderr or "")
        secs = time.monotonic() - t0
        rec = {"step": step, "piece": piece, "order": order, "accepted_before": self.accepted,
               "seconds": round(secs, 3), "exit": code, "args": args}
        took = parse_took(out + "\n" + err)
        if took:
            rec["judge_took"] = took
        tail = (out + err).strip().splitlines()[-6:]
        if code != 0:
            rec["tail"] = tail
        self.results.write(json.dumps(rec) + "\n")
        self.results.flush()
        return code, out, err, secs

    def record(self, rec):
        rec.setdefault("accepted_before", self.accepted)
        self.results.write(json.dumps(rec) + "\n")
        self.results.flush()


def parse_took(text):
    """Every `took X s: a 1.0 s, b 2.0 s` line, parsed."""
    found = []
    for line in text.splitlines():
        m = TOOK_RE.search(line.strip())
        if not m:
            continue
        entry = {"line": line.strip(), "total": float(m.group(1)), "parts": {}}
        if m.group(2):
            for part in m.group(2).split(","):
                pm = PART_RE.match(part)
                if pm:
                    entry["parts"][pm.group(1).strip()] = float(pm.group(2))
        found.append(entry)
    return found


def disk_usage(path):
    total = 0
    by_top = {}
    for root, _dirs, files in os.walk(path):
        parts = os.path.relpath(root, path).split(os.sep)
        if parts == ["."]:
            parts = ["(top)"]
        # Group by kind, not by piece: tools/*/units/*/<crate>/target, ...
        if parts[0] == "tools" and len(parts) >= 2:
            parts[1] = "*"
            if len(parts) >= 4 and parts[2] == "units":
                parts[3] = "*"
                if len(parts) >= 5 and parts[4].endswith("_rs"):
                    parts[4] = "<crate>"
                parts = parts[:6]
            elif len(parts) >= 4 and parts[2] == "build":
                if not parts[3].startswith("."):
                    parts[3] = "<unit>"
                parts = parts[:4]
            else:
                parts = parts[:3]
        else:
            parts = parts[:2]
        key = "/".join(parts)
        for f in files:
            try:
                sz = os.lstat(os.path.join(root, f)).st_blocks * 512
            except OSError:
                continue
            total += sz
            by_top[key] = by_top.get(key, 0) + sz
    return total, by_top


def tail_text(out, err, n=12):
    return "\n".join(((out or "") + (err or "")).strip().splitlines()[-n:])


def die(runner, where, code, out, err):
    msg = "probe: STOPPED at %s: exit %s\n%s" % (where, code, tail_text(out, err))
    runner.record({"step": "stopped", "where": where, "exit": code, "tail": tail_text(out, err).splitlines()})
    print(msg, flush=True)
    raise SystemExit(2)


def handoff(runner, step, args, piece, order, answer):
    """Run a hand-off command, answer it, run it again; returns the second run."""
    code, out, err, _ = runner.run(step + ":ask", args, piece, order)
    if code == 0:
        return code, out, err  # nothing asked (already answered)
    m = AWAIT_RE.search(err) or AWAIT_RE.search(out)
    if code != 1 or not m:
        die(runner, "%s %s (expected it to wait for an answer)" % (step, piece), code, out, err)
    resp = m.group(1)
    if not os.path.isabs(resp):
        resp = os.path.join(runner.proj, resp)
    with open(resp, "w") as fh:
        json.dump({"text": answer, "input_tokens": 0, "output_tokens": 0, "stop_reason": "end_turn"}, fh)
    code, out, err, _ = runner.run(step + ":answered", args, piece, order)
    if code == 1 and (AWAIT_RE.search(err) or AWAIT_RE.search(out)):
        # It asked again: the answer was not usable. Look once at the try's
        # record to say why (most often the script's own mistake).
        why = diagnose(runner.proj, piece, step)
        print("probe: the tool refused the script's answer for %s %s; its record says:\n%s"
              % (step, piece, why), flush=True)
        die(runner, "%s %s: the tool asked again, so the script's answer was refused "
            "(why: %s)" % (step, piece, why.splitlines()[0] if why else "no record found"),
            code, out, err)
    return code, out, err


def diagnose(proj, piece, step):
    """The failed checks of the newest try of `piece` at `step`, in a few lines."""
    unit = os.path.join(proj, "migration", "tools", TOOL, "units", piece)
    sub = "driver-attempts" if step == "gen-driver" else "attempts"
    root = os.path.join(unit, sub)
    try:
        tries = sorted((os.path.join(root, d) for d in os.listdir(root)), key=os.path.getmtime)
    except OSError:
        return ""
    if not tries:
        return ""
    lines = []
    for name in ("validation.json", "attempt-verdict.json", "attempt.json"):
        path = os.path.join(tries[-1], name)
        if not os.path.exists(path):
            continue
        with open(path) as fh:
            rec = json.load(fh)
        for c in rec.get("checks", []):
            if c.get("passed") is False or c.get("status") in ("fail", "failed"):
                lines.append("%s: %s" % (c.get("name"), str(c.get("detail", ""))[:600]))
        for t in rec.get("turns", []):
            lines.append("turn %s -> %s" % (t.get("kind"), t.get("result")))
    return "\n".join(lines)


def driver_reply(text):
    return "driver.c\n```c\n" + text + "```\nRUHARNESS_END_OF_OUTPUT\n"


def rust_reply(logic, ffi):
    return ("src/logic.rs\n```rust\n" + logic + "```\nsrc/ffi.rs\n```rust\n" + ffi +
            "```\nRUHARNESS_END_OF_OUTPUT\n")


def read_plan(proj):
    path = os.path.join(proj, "migration", "tools", TOOL, "plan.toml")
    with open(path, "rb") as fh:
        return tomllib.load(fh)


def plan_order(plan, plan_out):
    """The plan's order as `harness plan` prints it (plan.toml keeps no order)."""
    units = {u["id"]: u for u in plan.get("unit", [])}
    for line in plan_out.splitlines():
        if line.startswith("plan: execution order:"):
            return [u.strip() for u in line.split(":", 2)[2].split("->")], units
    return list(units), units


def record_timings(runner, uid, idx, stage):
    """The judge's own times of the last check (migration/.../build/<piece>/timings.json)."""
    path = os.path.join(runner.proj, "migration", "tools", TOOL, "build", uid, "timings.json")
    if os.path.exists(path):
        with open(path) as fh:
            runner.record({"step": "judge-timings", "stage": stage, "piece": uid, "order": idx,
                           "timings": json.load(fh)})


def checkpoint(runner, label):
    total, parts = disk_usage(os.path.join(runner.proj, "migration"))
    code, out, err, secs = runner.run("state-status", ["state", "status", "--tool", TOOL])
    runner.record({"step": "checkpoint", "label": label, "disk_bytes": total,
                   "disk_parts": parts, "status_seconds": round(secs, 3), "status_exit": code})
    print("probe: %s: migration/ is %.1f MB, state status %.2f s" % (label, total / 1e6, secs), flush=True)


def journey(args):
    outdir = os.path.abspath(args.out)
    os.makedirs(outdir, exist_ok=True)
    proj = os.path.join(outdir, "project")
    if os.path.exists(os.path.join(outdir, "results.jsonl")):
        os.rename(os.path.join(outdir, "results.jsonl"),
                  os.path.join(outdir, "results.%d.jsonl" % int(time.time())))
    t0 = time.monotonic()
    funcs, roots = write_project(proj, args.n, args.seed)
    lines = build_check(proj, outdir)
    runner = Runner(args.harness, proj, outdir)
    runner.record({"step": "write-project", "n": args.n, "seed": args.seed, "roots": len(roots),
                   "struct_files": sum(1 for f in funcs if f["struct"]),
                   "calls": sum(len(f["callees"]) for f in funcs),
                   "seconds": round(time.monotonic() - t0, 3), "printed_lines": lines})
    print("probe: wrote %d function files + main.c (%d roots), it builds and prints %d lines"
          % (args.n, len(roots), lines), flush=True)

    # The stranger's path to a plan (docs/topics/map.md: no build file, so
    # the map runs under a guess and `project accept` takes "it builds
    # without your project's settings").
    for step, a in [("map", ["project", "map"]),
                    ("accept", ["project", "accept", TOOL]),
                    ("scan", ["scan", "--tool", TOOL]),
                    ("plan", ["plan", "--tool", TOOL])]:
        code, out, err, secs = runner.run(step, a)
        print("probe: %s: exit %s in %.1f s" % (step, code, secs), flush=True)
        with open(os.path.join(outdir, "%s.out.txt" % step), "w") as fh:
            fh.write(out + "\n--- stderr ---\n" + err)
        if code != 0:
            die(runner, step, code, out, err)
        if step == "plan":
            plan_out = out + err
    checkpoint(runner, "after the plan")
    if args.stages_only:
        return

    plan = read_plan(proj)
    order, units = plan_order(plan, plan_out)
    by_file = {}
    for uid, u in units.items():
        for src in u.get("sources", u.get("files", [])):
            by_file[os.path.basename(src)] = uid
    fn_of_unit = {}
    for f in funcs:
        uid = by_file.get("f%04d.c" % f["k"])
        if uid:
            fn_of_unit[uid] = f
    main_unit = by_file.get("main.c")
    pieces = [u for u in order if u != main_unit]
    missing = [u for u in pieces if u not in fn_of_unit]
    if missing:
        print("probe: the plan holds pieces the script did not write: %s" % missing[:5], flush=True)
    if args.max_pieces is not None:
        pieces = pieces[:args.max_pieces]

    if args.with_run:
        with_run(runner, outdir, fn_of_unit, main_unit, roots, t0)
        return

    for idx, uid in enumerate(pieces, start=1):
        f = fn_of_unit[uid]
        common = ["--tool", TOOL, "--provider", "external", "--model", MODEL]
        code, out, err = handoff(runner, "gen-driver", ["gen-driver", uid] + common, uid, idx,
                                 driver_reply(c_driver(f)))
        if code != 0:
            die(runner, "gen-driver %s (the test program was refused)" % uid, code, out, err)
        record_timings(runner, uid, idx, "gen-driver")
        code, out, err = handoff(runner, "migrate", ["migrate", uid] + common, uid, idx,
                                 rust_reply(rust_logic(f), rust_ffi(f)))
        if code != 0:
            die(runner, "migrate %s (the Rust was not accepted)" % uid, code, out, err)
        record_timings(runner, uid, idx, "migrate")
        runner.accepted += 1
        if idx % 10 == 0 or idx == len(pieces):
            print("probe: %d of %d pieces accepted, %.0f s so far"
                  % (idx, len(pieces), time.monotonic() - t0), flush=True)
        if idx % 25 == 0:
            checkpoint(runner, "after %d pieces" % idx)
    if len(pieces) % 25 != 0:
        checkpoint(runner, "after %d pieces" % len(pieces))

    if args.no_main or args.max_pieces is not None or not main_unit:
        print("probe: the piece holding main was not migrated (by choice)", flush=True)
        return
    common = ["--tool", TOOL, "--provider", "external", "--model", MODEL]
    idx = len(pieces) + 1
    # The piece holding main has no test program: its check is the whole
    # program. Ask for its Rust directly; if the tool wants a test program
    # first, the record says so.
    code, out, err = handoff(runner, "migrate", ["migrate", main_unit] + common, main_unit, idx,
                             rust_reply(rust_main_logic(roots), rust_main_ffi(roots)))
    if code != 0:
        die(runner, "migrate %s (the program's start)" % main_unit, code, out, err)
    runner.accepted += 1
    checkpoint(runner, "after main")
    for step, a in [("inputs-check", ["inputs", "check", "--tool", TOOL]),
                    ("export", ["export", "--tool", TOOL, "--name", "probe", "--to", os.path.join(outdir, "export")])]:
        code, out, err, secs = runner.run(step, a)
        print("probe: %s: exit %s in %.1f s" % (step, code, secs), flush=True)
        with open(os.path.join(outdir, "%s.out.txt" % step), "w") as fh:
            fh.write(out + "\n--- stderr ---\n" + err)
        if code != 0:
            die(runner, step, code, out, err)
    write_accepted(runner, outdir)
    print("probe: the journey ended in %.0f s" % (time.monotonic() - t0), flush=True)


def write_accepted(runner, outdir):
    """DIR/accepted.txt: the pieces in Rust and accepted, as the plan says."""
    plan = read_plan(runner.proj)
    done = sorted(u["id"] for u in plan.get("unit", [])
                  if u.get("status") in ("verified", "merged"))
    with open(os.path.join(outdir, "accepted.txt"), "w") as fh:
        fh.write("".join(u + "\n" for u in done))
    runner.record({"step": "accepted", "count": len(done)})
    print("probe: %d pieces in Rust and accepted (accepted.txt)" % len(done), flush=True)


def answer_waiting(runner, fn_of_unit, main_unit, roots):
    """Answer every request of the tool's pieces that has no answer yet;
    how many were answered."""
    base = os.path.join(runner.proj, "migration", "tools", TOOL, "units")
    n = 0
    for uid in sorted(os.listdir(base)):
        for sub in ("driver-traces", "traces"):
            d = os.path.join(base, uid, sub)
            if not os.path.isdir(d):
                continue
            for name in sorted(os.listdir(d)):
                if not name.endswith(".request.json"):
                    continue
                resp = os.path.join(d, name[:-len(".request.json")] + ".response.json")
                if os.path.exists(resp):
                    continue
                if sub == "driver-traces":
                    text = driver_reply(c_driver(fn_of_unit[uid]))
                elif uid == main_unit:
                    text = rust_reply(rust_main_logic(roots), rust_main_ffi(roots))
                else:
                    f = fn_of_unit[uid]
                    text = rust_reply(rust_logic(f), rust_ffi(f))
                with open(resp, "w") as fh:
                    json.dump({"text": text, "input_tokens": 0, "output_tokens": 0,
                               "stop_reason": "end_turn"}, fh)
                n += 1
    return n


def with_run(runner, outdir, fn_of_unit, main_unit, roots, t0):
    """Every piece, the check on many real inputs and the export by
    `harness run`: run it; when it stops to wait, answer and run it again."""
    cmd = ["run", "--tool", TOOL, "--provider", "external", "--model", MODEL,
           "--name", "probe", "--to", os.path.join(outdir, "export")]
    started = time.monotonic()
    runs = 0
    log = open(os.path.join(outdir, "run.out.txt"), "w")
    while True:
        runs += 1
        code, out, err, secs = runner.run("run", cmd)
        log.write("=== run %d: exit %s in %.1f s\n%s\n--- stderr ---\n%s\n" % (runs, code, secs, out, err))
        log.flush()
        if code == 1 and ": waits for an answer — " in out:
            if answer_waiting(runner, fn_of_unit, main_unit, roots) == 0:
                die(runner, "run (it waits, but no question is left to answer)", code, out, err)
            if runs % 10 == 0:
                print("probe: harness run, %d runs so far, %.0f s" % (runs, time.monotonic() - started),
                      flush=True)
            continue
        if code != 0:
            die(runner, "run", code, out, err)
        break
    took = time.monotonic() - started
    runner.record({"step": "with-run", "runs": runs, "seconds": round(took, 3)})
    print("probe: harness run ended after %d runs in %.0f s" % (runs, took), flush=True)
    write_accepted(runner, outdir)
    print("probe: the journey ended in %.0f s" % (time.monotonic() - t0), flush=True)


# ---------------------------------------------------------------------------
# Summary
# ---------------------------------------------------------------------------

MARKS = [1, 10, 25, 50, 100, 150, 200, 250, 300, 400, 500, 750, 1000]


def summarize(outdir):
    recs = []
    with open(os.path.join(outdir, "results.jsonl")) as fh:
        for line in fh:
            if line.strip():
                recs.append(json.loads(line))
    lines = []
    w = lines.append
    head = next((r for r in recs if r["step"] == "write-project"), {})
    w("scale probe summary: N = %s function files + main.c, %s calls, %s roots called by main"
      % (head.get("n"), head.get("calls"), head.get("roots")))
    stages = {}
    for r in recs:
        if "seconds" in r and r["step"] not in ("checkpoint", "judge-timings"):
            s = stages.setdefault(r["step"], [0, 0.0])
            s[0] += 1
            s[1] += r["seconds"]
    w("")
    w("seconds per stage (count, total, mean):")
    for k, (c, t) in stages.items():
        w("  %-22s %5d  %9.1f  %7.2f" % (k, c, t, t / c))
    per = {}
    for r in recs:
        if r.get("order") and "seconds" in r:
            per.setdefault(r["step"], {})[r["order"]] = r
    last = max((o for d in per.values() for o in d), default=0)
    marks = [m for m in MARKS if m <= last] + ([last] if last and last not in MARKS else [])
    w("")
    w("per-piece seconds at piece number (pieces accepted before it = number - 1):")
    w("  %-22s" % "step" + "".join("%8d" % m for m in marks))
    for step, d in per.items():
        w("  %-22s" % step + "".join(("%8.2f" % d[m]["seconds"]) if m in d else "%8s" % "-" for m in marks))
    # The judge's own parts, from timings.json when present, else from its line.
    # The judge's printed `took` lines (gen-driver prints two: the check of
    # the candidate, with its planted bugs, and the check where it now lives).
    printed = {}
    for r in recs:
        if r.get("order") and r.get("judge_took"):
            for i, t in enumerate(r["judge_took"]):
                label = "%s #%d" % (r["step"], i + 1)
                printed.setdefault(label + " total", {})[r["order"]] = t["total"]
                for part, v in t["parts"].items():
                    printed.setdefault(label + " / " + part, {})[r["order"]] = v
    if printed:
        w("")
        w("the judge's printed `took` lines, seconds (#1 = first such line of the command):")
        w("  %-52s" % "line / part" + "".join("%8d" % m for m in marks))
        for name in sorted(printed):
            d = printed[name]
            w("  %-52s" % name[:52] + "".join(("%8.2f" % d[m]) if m in d else "%8s" % "-" for m in marks))
    for stage in ("gen-driver", "migrate"):
        jt = {r["order"]: r["timings"] for r in recs
              if r["step"] == "judge-timings" and r.get("stage", "migrate") == stage}
        if jt:
            judge_table(w, jt, marks, stage)
    cps = [r for r in recs if r["step"] == "checkpoint"]
    if cps:
        w("")
        w("migration/ on disk and `state status`:")
        for r in cps:
            big = sorted(r["disk_parts"].items(), key=lambda kv: -kv[1])[:3]
            w("  %-20s %8.1f MB  status %6.2f s   biggest: %s" % (
                r["label"], r["disk_bytes"] / 1e6, r["status_seconds"],
                ", ".join("%s %.1f MB" % (k, v / 1e6) for k, v in big)))
    stops = [r for r in recs if r["step"] == "stopped"]
    for r in stops:
        w("")
        w("STOPPED at %s (exit %s):" % (r["where"], r["exit"]))
        for t in r.get("tail", []):
            w("  | " + t)
    text = "\n".join(lines) + "\n"
    with open(os.path.join(outdir, "summary.txt"), "w") as fh:
        fh.write(text)
    print(text)


def judge_table(w, jt, marks, stage):
    if True:
        parts = {}
        for o, t in jt.items():
            for c in t.get("checks", []):
                parts.setdefault(c.get("name"), {})[o] = c.get("ms", 0) / 1000.0
                for st in c.get("parts", []):
                    d = parts.setdefault("  " + c.get("name") + " / " + st.get("name", "?"), {})
                    d[o] = d.get(o, 0.0) + st.get("ms", 0) / 1000.0
            if "total_ms" in t:
                parts.setdefault("total", {})[o] = t["total_ms"] / 1000.0
        w("")
        w("the judge's own times in the last %s run of each piece (timings.json), seconds:" % stage)
        w("  %-52s" % "check" + "".join("%8d" % m for m in marks) + "   growth")
        for name, d in parts.items():
            vals = [d.get(m) for m in marks]
            first = next((v for v in vals if v is not None), None)
            lastv = next((v for v in reversed(vals) if v is not None), None)
            grow = ""
            if first is not None and lastv is not None:
                grow = "flat" if abs(lastv - first) < max(0.15, 0.25 * first) else ("x%.1f" % (lastv / first) if first > 0.01 else "grows")
            w("  %-52s" % name[:52] + "".join(("%8.2f" % v) if v is not None else "%8s" % "-" for v in vals) + "   " + grow)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[1])
    ap.add_argument("--harness", required=False)
    ap.add_argument("--n", type=int, default=30)
    ap.add_argument("--out", required=True)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--stages-only", action="store_true")
    ap.add_argument("--max-pieces", type=int)
    ap.add_argument("--no-main", action="store_true")
    ap.add_argument("--summary-only", action="store_true")
    ap.add_argument("--with-run", action="store_true")
    args = ap.parse_args()
    if args.with_run and (args.max_pieces is not None or args.no_main):
        ap.error("--with-run moves every piece: it takes neither --max-pieces nor --no-main")
    if not args.summary_only:
        if not args.harness:
            ap.error("--harness is needed")
        try:
            journey(args)
        except SystemExit as e:
            if e.code not in (None, 0, 2):
                raise
    summarize(os.path.abspath(args.out))


if __name__ == "__main__":
    main()
