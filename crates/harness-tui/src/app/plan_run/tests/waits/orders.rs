//! How a command ended is told by the read that began after its end: every
//! order in which that read, the reads around it, the person's `g` and the
//! person's Esc can come, with the loader itself.

use super::*;
use crate::app::pump_loads;
use crate::app::recheck_run::RecheckRun;
use crate::load::Loader;
use std::sync::mpsc::{channel, Receiver, Sender};

/// Whose command ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Whose {
    /// One the chat asked for (u-cache's test program): the chat is to be told.
    TheChats,
    /// The run's own Accept, last re-check, or first step of the program's end.
    Accept,
    Recheck,
    FinishStep,
    /// A piece's re-check in a run of re-checks.
    APieces,
}

/// The read on its way when the command ends. With a run on none is an
/// earlier end's: an end's read is what the run decides that command by, or
/// what the chat is told by, and only then does the next command of either
/// start (some of the run's own steps look at the chat's quiet and not at the
/// reads, so that a tick's or a `g`'s read may be on its way as one starts);
/// and the person's own acts are refused while the run is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Older {
    None,
    /// The tick's.
    Tick,
    /// One for a `g` pressed while the command ran.
    Key,
    /// The tick's, and a `g` pressed while the command ran is asked for too.
    TickThenKey,
    /// The one after the end of the command before this one (no run on).
    AnEarlierEnd,
}

/// The person's `g`, when it is not one of [`Older`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum G {
    None,
    /// In the pass of the loop in which the command ends.
    SamePass,
    /// In the pass after it: the read after the end is asked for, and has
    /// begun unless another is on its way.
    After,
}

/// The person's Esc.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Esc {
    None,
    /// After the command's end, before any read lands.
    BeforeTheRead,
    /// Once the read after the end has failed.
    AfterItFailed,
    /// Once the project can be read and nothing is owed.
    AtTheEnd,
}

#[derive(Debug, Clone, Copy)]
struct Order {
    whose: Whose,
    run_on: bool,
    /// The project could not be read before the command ended either.
    unread: bool,
    older: Older,
    /// What each read finds: the one on its way at the end, the first that
    /// began after it, and the next.
    older_good: bool,
    after_good: bool,
    next_good: bool,
    g: G,
    esc: Esc,
}

/// The orders walked; `every`: also those that repeat another in all that this
/// test looks at. Not among them, because they cannot happen: an
/// earlier end's read with a run on ([`Older`]); Esc with no run on, which has
/// nothing to stop; Esc after a read that did not fail; a `g` held back when
/// the command ends, since one is held back only while no command runs and a
/// run that waits starts none.
///
/// Left out unless `every`: a project unread before the end, for a command
/// that is not the chat's (nothing is owed then but what the run decides), but
/// for the one shape that lost what a command came to: a read on its way at
/// the end and a `g` in the same pass, with no Esc; a next read that fails when
/// the first one after the end was good, which told it; and Esc at the end
/// together with a `g`.
fn orders(every: bool) -> Vec<Order> {
    let both = [true, false];
    let mut all = Vec::new();
    for (whose, run_on) in [
        (Whose::TheChats, true),
        (Whose::TheChats, false),
        (Whose::Accept, true),
        (Whose::Recheck, true),
        (Whose::FinishStep, true),
        (Whose::APieces, true),
    ] {
        for older in [
            Older::None,
            Older::Tick,
            Older::Key,
            Older::TickThenKey,
            Older::AnEarlierEnd,
        ] {
            for g in [G::None, G::SamePass, G::After] {
                for esc in [
                    Esc::None,
                    Esc::BeforeTheRead,
                    Esc::AfterItFailed,
                    Esc::AtTheEnd,
                ] {
                    for bits in 0..16 {
                        let bit = |n: usize| both[(bits >> n) & 1];
                        let o = Order {
                            whose,
                            run_on,
                            unread: bit(0),
                            older,
                            older_good: bit(1),
                            after_good: bit(2),
                            next_good: bit(3),
                            g,
                            esc,
                        };
                        let cannot = (older == Older::AnEarlierEnd && run_on)
                            || (esc != Esc::None && !run_on)
                            || (esc == Esc::AfterItFailed && o.after_good);
                        // The same order twice: no older read to be good or
                        // not. An earlier end's read, with the project unread
                        // before it: the person's second command could not
                        // have been started then (the review and the dialog's
                        // Run both refuse); and where that read fails while
                        // the second command runs, it is no longer on its way
                        // at this end, which is the order "no older read,
                        // unread before". A run of its own command
                        // alone is over with it (one piece, no step after), so
                        // there is nothing to stop at the end but for the chat
                        // and the re-checks.
                        let twice = (older == Older::None && !o.older_good)
                            || (older == Older::AnEarlierEnd && o.unread)
                            || (esc == Esc::AtTheEnd
                                && !matches!(whose, Whose::TheChats | Whose::APieces));
                        let lost = older != Older::None && g == G::SamePass && esc == Esc::None;
                        let repeats = (o.unread && whose != Whose::TheChats && !lost)
                            || (o.after_good && !o.next_good)
                            || (esc == Esc::AtTheEnd && g != G::None);
                        if !cannot && !twice && (every || !repeats) {
                            all.push(o);
                        }
                    }
                }
            }
        }
    }
    all
}

/// A read the loader has begun and holds until the test lets it go.
#[derive(Clone)]
struct Begun {
    /// It began after the command's end.
    after_end: bool,
    /// Its number.
    seq: u64,
}

/// The cockpit with its loop's order of doing things and the loader itself,
/// each read held back until it is let go.
struct Cockpit {
    a: App,
    log: PathBuf,
    loader: Loader,
    whys: Vec<(u64, LoadWhy)>,
    begins: Receiver<()>,
    go: Sender<()>,
    then: fn(&mut App),
    mistake: Option<Mistake>,
    begun: Option<Begun>,
    ended: bool,
    /// Reads that began after the end and that the cockpit was given: how many,
    /// and whether one of them was good.
    landed: usize,
    good: bool,
    /// The first of them failed.
    first_failed: bool,
    /// What the loop found wrong, and what the run said of a command that
    /// ended while the project could not be read.
    wrong: Vec<String>,
}

/// So many wrong orders end the walk.
const ENOUGH: usize = 12;

const LONG: Duration = Duration::from_secs(30);

impl Cockpit {
    fn new(a: App, log: PathBuf, then: fn(&mut App)) -> Cockpit {
        let (began, begins) = channel();
        let (go, let_go) = channel::<()>();
        let loader = Loader::spawn(move |target: &Path| {
            let _ = began.send(());
            let _ = let_go.recv();
            crate::load::read_tool(target, None)
        })
        .unwrap();
        Cockpit {
            a,
            log,
            loader,
            whys: Vec::new(),
            begins,
            go,
            then,
            mistake: None,
            begun: None,
            ended: false,
            landed: 0,
            good: false,
            first_failed: false,
            wrong: Vec::new(),
        }
    }

    /// One pass of the loop (`main.rs`): the reads, the command's end, the
    /// tick, the steps, then the person's `g`.
    fn pass(&mut self, ends: Option<fn(&mut App, &Path)>, ticks: bool, g: bool) {
        if pump_loads(&mut self.a, &mut self.loader, &mut self.whys) && self.a.unread().is_none() {
            // What the copy's files do not hold.
            (self.then)(&mut self.a);
        }
        if (self.begun.as_ref()).is_some_and(|b| self.whys.iter().all(|(s, _)| *s > b.seq)) {
            self.begun = None;
        }
        // One that nothing is in the way of begins at once.
        self.begin();
        if let Some(ends) = ends {
            ends(&mut self.a, &self.log);
            self.ended = true;
        }
        if ticks {
            self.a.tick();
        }
        if !self.a.running {
            for step in [App::chat_step, App::plan_run_step, App::recheck_run_step] {
                match step(&mut self.a, quiet()) {
                    Command::None => {}
                    Command::Spawn(p) => {
                        self.a.on_spawned(&p);
                        break;
                    }
                    c => panic!("{c:?}"),
                }
            }
        }
        if g {
            self.a.request_load(LoadWhy::Key);
        }
        self.look();
    }

    /// Nothing may be owed with the project readable and no read asked for or
    /// on its way: nobody would tell it.
    fn look(&mut self) {
        let a = &self.a;
        let reads = a.load_request.is_some() || a.loading;
        if a.unread().is_none() && !reads && self.owed() {
            self.wrong.push("owed, and nothing reads".into());
        }
    }

    fn owed(&self) -> bool {
        let asks = &self.a.asks;
        !asks.outcome.is_empty() || asks.reaped_unread || !asks.later.is_empty()
    }

    /// The read the loader has begun, waited for when one is asked for.
    fn begin(&mut self) -> bool {
        if self.begun.is_none() && !self.whys.is_empty() {
            self.begins.recv_timeout(LONG).expect("a read begins");
            self.begun = Some(Begun {
                after_end: self.ended,
                seq: self.whys.last().unwrap().0,
            });
        }
        self.begun.is_some()
    }

    /// The read on its way ends, good or failed by what is on the disk: passes
    /// until the loop has it.
    fn lands(&mut self, good: bool) {
        // What is asked for already is asked of the loader before it ends.
        self.pass(None, false, false);
        assert!(self.begin(), "a read is on its way");
        match (good, self.mistake.is_some()) {
            (true, true) => self.mistake.take().unwrap().mend(),
            (false, false) => self.mistake = Some(Mistake::in_config(&self.a)),
            _ => {}
        }
        let read = self.begun.clone().unwrap();
        let first = self.whys[0].0;
        // A read is dropped for a later one of a `g` or of a command's end
        // (the loader's rule, `fold_loaded`): that later one says it.
        let dropped = (self.whys.iter()).any(|(s, w)| *s > read.seq && *w >= LoadWhy::Reaped);
        self.go.send(()).unwrap();
        // Counted before the pass that lands it: the steps of that pass may
        // tell already.
        if read.after_end && !dropped {
            self.first_failed |= self.landed == 0 && !good;
            self.landed += 1;
            self.good |= good;
        }
        let end = Instant::now() + LONG;
        while self.whys.first().is_some_and(|(seq, _)| *seq == first) {
            assert!(Instant::now() < end, "the read never landed");
            std::thread::sleep(Duration::from_millis(1));
            self.pass(None, false, false);
        }
        // The request that waited for it is made now.
        self.pass(None, false, false);
    }

    fn run_on(&self) -> bool {
        self.a.plan_run.is_some() || self.a.recheck_run.is_some()
    }
}

/// `a` with a run of re-checks in place of the plan's run, its first piece's
/// command running: one whose crate the copy holds, twice.
fn re_checks_run(a: &mut App, _log: &Path) {
    let id = "u001-katajainen";
    let digest = {
        let u = a.snapshot.unit(id).unwrap();
        let dir = u.crate_dir.clone().unwrap();
        harness_core::program::crate_digest_of(&u.unit, &dir).unwrap()
    };
    a.plan_run = None;
    let pieces = vec![(id.to_string(), digest.clone()), (id.to_string(), digest)];
    a.recheck_run = Some(RecheckRun::new(pieces, Instant::now()));
    let Command::Spawn(p) = a.recheck_run_step(Instant::now()) else {
        panic!("the first starts: {}", said(a))
    };
    a.on_spawned(&p);
}

/// That piece as a check that did not finish leaves it, neither green nor red.
fn not_checked(a: &mut App) {
    let u = (a.snapshot.units.iter_mut()).find(|u| u.unit.id == "u001-katajainen");
    u.unwrap().report.verdict.green = None;
}

/// The order `o`, walked: what was wrong.
fn walk(n: usize, o: Order) -> Vec<String> {
    let tag = format!("plan-orders-{n:04}");
    let tmp = TmpDir::new(&tag);
    let (mut a, log) = finishing_run(&tag, &tmp, RunChoice::Accept);
    // Each command ends with neither its yes nor its no, so that a sentence of
    // it can add that the project could not be read then.
    type On = fn(&mut App, &Path);
    let place = |name: &str| {
        let p = places().into_iter().find(|p| p.name == name).unwrap();
        (p.to, p.ends.unwrap(), p.then)
    };
    let (to, ends, then): (On, On, fn(&mut App)) = match o.whose {
        Whose::TheChats => place("its test program could not be made"),
        Whose::Accept => place("its Accept does not hold"),
        Whose::Recheck => place("the last re-check does not finish"),
        Whose::FinishStep => place("the check on real inputs does not finish"),
        Whose::APieces => (re_checks_run, |a, _| exits(a, 1), not_checked),
    };
    to(&mut a, &log);
    if !o.run_on {
        a.plan_run = None;
    }
    let mut c = Cockpit::new(a, log, then);
    let mut told_twice = Vec::new();
    if o.older == Older::AnEarlierEnd {
        // Another command of the chat's before it, its end's read on its way
        // when this one ends.
        ask(&mut c.a, "r2", "harness_gen_driver", "u-hash");
        let next = c.a.asks.requests.pop_front().expect("on its line");
        c.pass(Some(ends), false, false);
        c.ended = false;
        c.a.on_spawned(&next.pending);
        told_twice.push("r2");
    }
    if o.unread {
        c.pass(None, true, false);
        c.pass(None, false, false);
        c.lands(false);
        assert!(c.a.unread().is_some());
    }
    match o.older {
        Older::None => {}
        Older::Tick | Older::TickThenKey => c.pass(None, true, false),
        Older::Key => c.pass(None, false, true),
        Older::AnEarlierEnd => {}
    }
    if o.older != Older::None {
        c.pass(None, false, o.older == Older::TickThenKey);
        assert!(c.begin() && c.a.loading);
        if o.older == Older::TickThenKey {
            c.pass(None, false, false);
        }
    }

    // What must hold after each read: how the command ended is told, or what
    // it came to decided, once a good read that began after the end has landed;
    // with no run on (or none any more) by the first such read, good or failed.
    let mut wrong = Vec::new();
    let check = |c: &Cockpit, wrong: &mut Vec<String>, at: &str| {
        let reads = c.a.load_request.is_some() || c.a.loading;
        let told = c.a.asks.outcome.is_empty();
        let decided = match o.whose {
            Whose::TheChats => told,
            Whose::Accept => (c.a.plan_run.as_ref()).is_none_or(|r| r.accepting.is_none()),
            Whose::Recheck => (c.a.plan_run.as_ref()).is_none_or(|r| r.recheck.is_none()),
            Whose::FinishStep => (c.a.plan_run.as_ref()).is_none_or(|r| r.finishing.is_none()),
            Whose::APieces => (c.a.recheck_run.as_ref()).is_none_or(|r| !r.done.is_empty()),
        };
        let may = c.good || (!c.run_on() && c.landed > 0);
        if decided && !may {
            wrong.push(format!("{at}: told by no read that began after the end"));
        }
        // The run's own command is decided by a step, which waits for a read
        // that is on its way and for the project.
        let must = match o.whose {
            Whose::TheChats => may,
            _ => may && !reads && (c.a.unread().is_none() || !c.run_on()),
        };
        if must && !decided {
            wrong.push(format!("{at}: not told"));
        }
    };

    c.pass(Some(ends), false, o.g == G::SamePass);
    assert!(!c.a.running, "it ended");
    check(&c, &mut wrong, "at the end");
    let esc = |c: &mut Cockpit| match c.a.plan_run.is_some() {
        true => c.a.plan_run_esc(),
        false if c.a.recheck_run.is_some() => c.a.recheck_run_esc(),
        false => {}
    };
    // The read after the end is asked for in this pass's first act.
    c.pass(None, false, o.g == G::After);
    if o.esc == Esc::BeforeTheRead {
        esc(&mut c);
    }
    c.pass(None, false, false);
    check(&c, &mut wrong, "the read asked for");
    if o.older != Older::None {
        c.lands(o.older_good);
        check(&c, &mut wrong, "the older read landed");
    }
    c.lands(o.after_good);
    check(&c, &mut wrong, "the first read after the end landed");
    let mut stopping = o.esc == Esc::BeforeTheRead;
    if o.esc == Esc::AfterItFailed {
        stopping = true;
        esc(&mut c);
        c.pass(None, false, false);
        check(&c, &mut wrong, "Esc after it failed");
    }
    // The next read: the `g`'s, or the tick's while something is waited for.
    c.pass(None, true, false);
    c.pass(None, false, false);
    if c.begin() {
        c.lands(o.next_good);
        check(&c, &mut wrong, "the next read landed");
    }

    // The project can be read from here on. A run that waits is read for by
    // itself; with none on it is the person who reads.
    for n in 0.. {
        if n > 20 {
            wrong.push("reads do not end".into());
            break;
        }
        c.pass(None, false, false);
        if !c.begin() {
            if c.a.unread().is_none() {
                break;
            }
            let ticks = c.run_on();
            c.pass(None, ticks, !ticks);
            c.pass(None, false, false);
            if !c.begin() {
                wrong.push("a run waits, and nothing reads for it".into());
                break;
            }
        }
        c.lands(true);
    }
    check(&c, &mut wrong, "the project can be read");
    if c.owed() {
        wrong.push("still owed at the end".into());
    }

    // A run that is still on goes on at its next step, or has stopped.
    stopping |= o.esc == Esc::AtTheEnd;
    if stopping {
        if o.esc == Esc::AtTheEnd {
            esc(&mut c);
        }
        c.pass(None, false, false);
        // The next piece's re-check had begun: it stops after that.
        if c.a.running && o.whose == Whose::APieces {
            c.pass(Some(|a, _| exits(a, 1)), false, false);
            c.pass(None, false, false);
            c.lands(true);
        }
        if c.run_on() {
            wrong.push(format!("Esc does not stop it: {}", said(&c.a)));
        }
    } else if o.run_on {
        match o.whose {
            // Told, the chat ends its reply: the piece is decided.
            Whose::TheChats => {
                turn_ends(&mut c.a);
                c.pass(None, false, false);
                if c.run_on() {
                    wrong.push("the piece is not decided".into());
                }
            }
            // The next piece's command runs.
            Whose::APieces => {
                if !c.a.running {
                    wrong.push("the next piece is not re-checked".into());
                }
            }
            _ => {
                if c.run_on() {
                    wrong.push(format!("the run does not go on: {}", status(&c.a)));
                }
            }
        }
    }

    // That the project could not be read when it ended: true exactly when the
    // first read that began after the end failed. Said where the run goes on by
    // what the command came to; a run stopped before that says its own end.
    if o.run_on && !stopping && o.esc == Esc::None {
        let mut all = c.a.last.clone().unwrap_or_default();
        all.extend(c.a.last_not_moved.iter().map(|(_, why)| why.clone()));
        if let Some(r) = &c.a.recheck_run {
            all.push_str(&format!("{:?}", r.done));
        }
        let says = all.contains("the project could not be read when it ended");
        if says != c.first_failed {
            wrong.push(format!(
                "the first read after the end failed is {}, and it says {all:?}",
                c.first_failed
            ));
        }
    }

    // And the chat heard it once.
    if o.whose == Whose::TheChats {
        told_twice.push("r1");
        for rid in told_twice {
            let _ = wait_denial(&c.log, rid);
            let times = (sent(&c.log, 0).iter())
                .filter(|v| v["response"]["request_id"] == rid)
                .count();
            if times != 1 {
                wrong.push(format!("{rid} is told {times} times"));
            }
        }
    }
    wrong.append(&mut c.wrong);
    wrong.dedup();
    wrong
}

/// For every order of [`orders`] (`RUHARNESS_ORDERS=every`: with those that
/// repeat another; a number: that one of them all, alone): how the command ended is told exactly once;
/// with a run on, with the first good read that began after it ended, whoever
/// asked for that read, and never by one that began before; with no run on, or
/// none any more, with the first read that began after it, good or failed. What
/// the run's own command came to is decided by the same rule, once no read is
/// on its way. The run's sentence adds that the project could not be read when
/// the command ended exactly when that first read failed. And at the end the
/// project can be read, nothing is owed that no read would tell, a run that is
/// on goes on, and Esc stops it.
#[test]
fn how_a_command_ended_is_told_once_by_the_first_good_read_begun_after_it() {
    let which = std::env::var("RUHARNESS_ORDERS").unwrap_or_default();
    let one = which.parse::<usize>().ok();
    let numbered: Vec<(usize, Order)> = orders(which == "every" || one.is_some())
        .into_iter()
        .enumerate()
        .filter(|(n, _)| one.is_none_or(|one| one == *n))
        .collect();
    let mut wrong = Vec::new();
    let mut walked = 0;
    // Four at a time, each on a thread of its own: its folders go with it.
    for some in numbered.chunks(4) {
        if wrong.len() >= ENOUGH {
            break;
        }
        std::thread::scope(|s| {
            let walks: Vec<_> = (some.iter())
                .map(|(n, o)| (n, o, s.spawn(|| walk(*n, *o))))
                .collect();
            for (n, o, w) in walks {
                walked += 1;
                match w.join() {
                    Ok(found) if found.is_empty() => {}
                    Ok(found) => wrong.push(format!("{n} {o:?}\n    {}", found.join("\n    "))),
                    Err(_) => wrong.push(format!("{n} {o:?}\n    it panicked")),
                }
            }
        });
    }
    assert!(
        wrong.is_empty(),
        "{} of {walked} orders wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    assert_eq!(walked, numbered.len());
    eprintln!("{walked} orders walked");
}
