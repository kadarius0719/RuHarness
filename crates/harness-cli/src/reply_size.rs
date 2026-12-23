//! How long a model's reply will be, against the reply limit a request
//! carries (`max_tokens`): the counting a "make it faster" try's check and a
//! first translation's check share, and the words that say where the limit
//! is set. Only a direct model connection cuts a reply at the limit
//! ([`harness_calls_the_model`]); the `external` hand-off (the chat, or a
//! person) and `replay` are never checked here.

use anyhow::{bail, Result};
use harness_core::attempts::AttemptRecord;
use harness_core::config::{
    harness_calls_the_model, MigrateSection, CONFIG_FILE, MAX_TOKENS_LIMIT, REPLY_CUT_SHORT,
};
use harness_core::inputs_check::thousands;
use harness_core::ledger::Ledger;
use harness_core::{TargetContext, Unit};

/// Characters a token holds, at the fewest: characters ÷ this is the most
/// tokens they can take. A token is 3 to 4 characters.
pub(crate) const CHARS_PER_TOKEN_FEWEST: u64 = 3;
/// Characters a token holds, at the most: characters ÷ this is the fewest
/// tokens they can take.
pub(crate) const CHARS_PER_TOKEN_MOST: u64 = 4;
/// The Rust of a first translation per character of the piece's own C files
/// (not its headers), in tenths, at the least. Basis: the Rust of the
/// accepted pieces of a real project ran 1.0 to 1.7 times the characters
/// of the piece's own C files (a review, 2026-12-16).
pub(crate) const RUST_PER_C_TENTHS_LEAST: u64 = 10;
/// The same, at the most (see [`RUST_PER_C_TENTHS_LEAST`]).
pub(crate) const RUST_PER_C_TENTHS_MOST: u64 = 17;
/// A suggested limit is a multiple of this.
const SUGGEST_STEP: u64 = 4096;

/// The most tokens `chars` characters can take.
pub(crate) fn tokens_at_most(chars: u64) -> u64 {
    chars.div_ceil(CHARS_PER_TOKEN_FEWEST)
}

/// How many tokens a first translation's reply will be, from the piece's C.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Estimate {
    /// The fewest: the C's characters × 1.0 ÷ 4.
    pub low: u64,
    /// The most: the C's characters × 1.7 ÷ 3.
    pub high: u64,
}

/// The estimate for a piece whose own C files hold `c_chars` characters.
pub(crate) fn estimate(c_chars: u64) -> Estimate {
    Estimate {
        low: c_chars.saturating_mul(RUST_PER_C_TENTHS_LEAST) / (10 * CHARS_PER_TOKEN_MOST),
        high: tokens_at_most(c_chars.saturating_mul(RUST_PER_C_TENTHS_MOST).div_ceil(10)),
    }
}

/// The characters of `unit`'s own C files (its headers left out), as their
/// sizes on disk. A file that is not there is left out: the run's own
/// checks say so.
pub(crate) fn c_chars(ctx: &TargetContext, unit: &Unit) -> u64 {
    unit.files
        .iter()
        .filter(|f| !is_header(f))
        .filter_map(|f| std::fs::symlink_metadata(ctx.root.join(f)).ok())
        .filter(|m| m.file_type().is_file())
        .map(|m| m.len())
        .sum()
}

fn is_header(file: &str) -> bool {
    std::path::Path::new(file)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e, "h" | "hh" | "hpp" | "hxx"))
}

/// Where the reply limit of a stage is set: the table and the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Setting {
    /// `[llm.migrate]` when the stage sets its own, else `[llm]` with the
    /// stage's table named as the other way.
    pub table: String,
    /// The project's `harness.toml`, as the person finds it from the
    /// project's folder: a mapped tool's own file under `migration/tools/`.
    pub file: String,
}

/// The project's `harness.toml`, as [`Setting::file`] names it.
pub(crate) fn config_file(ctx: &TargetContext) -> String {
    if ctx.tool.is_none() {
        return CONFIG_FILE.to_string();
    }
    let path = ctx.ledger.join(CONFIG_FILE);
    path.strip_prefix(&ctx.root)
        .unwrap_or(&path)
        .display()
        .to_string()
}

/// Where `section`'s (`migrate`, `driver`) reply limit is set for `ctx`.
pub(crate) fn setting(
    ctx: &TargetContext,
    section: &str,
    stage: Option<&MigrateSection>,
) -> Setting {
    let file = config_file(ctx);
    let table = if stage.and_then(|m| m.max_tokens).is_some() {
        format!("[llm.{section}]")
    } else {
        format!("[llm] (or [llm.{section}], for this stage alone)")
    };
    Setting { table, file }
}

/// What to do about a first translation's reply and the limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reply {
    /// It fits: nothing is said.
    Fits,
    /// It may not fit: one line is said and the run goes on.
    MayNotFit(String),
    /// It cannot fit: the run is refused with these words, nothing sent.
    CannotFit(String),
}

/// A number of tokens to the nearest thousand, with commas.
fn about(tokens: u64) -> String {
    thousands((tokens + 500) / 1000 * 1000)
}

/// The decision for a first translation of `unit` through a direct model
/// connection whose reply limit is `max_tokens`.
pub(crate) fn first_reply(unit: &str, est: Estimate, max_tokens: u32, at: &Setting) -> Reply {
    let limit = u64::from(max_tokens);
    if est.high <= limit {
        return Reply::Fits;
    }
    let size = if about(est.low) == about(est.high) {
        format!("about {} tokens", about(est.high))
    } else {
        format!("about {} to {} tokens", about(est.low), about(est.high))
    };
    let Setting { table, file } = at;
    if est.low > MAX_TOKENS_LIMIT {
        return Reply::CannotFit(format!(
            "{unit}'s Rust will be {size}: too large for one reply from a model reached with a \
             reply limit, which is at most {} tokens. Nothing was sent. The chat and the hand-off \
             (--provider external) have no such limit",
            thousands(MAX_TOKENS_LIMIT)
        ));
    }
    let fit = est
        .high
        .div_ceil(SUGGEST_STEP)
        .saturating_mul(SUGGEST_STEP)
        .min(MAX_TOKENS_LIMIT);
    let way = format!(
        "set max_tokens = {fit} under {table} in {file}, or answer through the hand-off \
         (--provider external), which has no such limit"
    );
    if est.low > limit {
        Reply::CannotFit(format!(
            "{unit}'s Rust will be {size}, and this model's reply stops at {} tokens \
             (max_tokens): the reply would be cut short, so nothing was sent. To translate it, \
             {way}",
            thousands(limit)
        ))
    } else {
        Reply::MayNotFit(format!(
            "migrate: {unit}'s Rust may be {size}, and this model's reply stops at {} tokens \
             (max_tokens): the reply may be cut short. To be safe, {way}",
            thousands(limit)
        ))
    }
}

/// Before a first translation of `unit` goes to `provider`: refused when its
/// reply cannot fit `max_tokens`, one line said when it may not. Nothing for
/// the `external` hand-off and `replay`.
pub(crate) fn check_first_reply(
    ctx: &TargetContext,
    unit: &Unit,
    provider: &str,
    max_tokens: u32,
    stage: Option<&MigrateSection>,
) -> Result<()> {
    if !harness_calls_the_model(provider) {
        return Ok(());
    }
    let at = setting(ctx, "migrate", stage);
    match first_reply(&unit.id, estimate(c_chars(ctx, unit)), max_tokens, &at) {
        Reply::Fits => Ok(()),
        Reply::MayNotFit(line) => {
            crate::out(line);
            Ok(())
        }
        Reply::CannotFit(words) => bail!(words),
    }
}

/// The line said when the reply `record` ended with was cut short: at
/// `max_tokens`, the setting, where it is, and a value to try, with the
/// hand-off as the other way; for a hand-off, which has no limit of its own
/// ([`harness_calls_the_model`]), the words the cockpit has too
/// ([`harness_core::cut_short::hand_off_words`]), whose way out is `again`
/// ([`with_retry`]). The try is one this command just ran or verified, so of
/// the piece as it is now. `prefix` is the command's (`migrate`).
pub(crate) fn cut_short_line(
    prefix: &str,
    max_tokens: u32,
    at: &Setting,
    ledger: &Ledger,
    record: &AttemptRecord,
    again: &str,
) -> String {
    if !harness_calls_the_model(&record.provider_kind) {
        let way = format!("run `{again}`");
        let words = harness_core::cut_short::hand_off_words(ledger, record, &way, true);
        return format!("{prefix}: {REPLY_CUT_SHORT}: {words}");
    }
    limit_line(prefix, max_tokens, at)
}

/// This run's own command, `resume`, with `--retry` when it was not given.
pub(crate) fn with_retry(resume: &str, given: bool) -> String {
    match given {
        true => resume.to_string(),
        false => format!("{resume} --retry"),
    }
}

/// [`cut_short_line`] where the limit was real.
fn limit_line(prefix: &str, max_tokens: u32, at: &Setting) -> String {
    let limit = u64::from(max_tokens);
    let Setting { table, file } = at;
    let more = limit.saturating_mul(2).min(MAX_TOKENS_LIMIT);
    if limit >= MAX_TOKENS_LIMIT {
        return format!(
            "{prefix}: {REPLY_CUT_SHORT} at the reply limit of {} tokens (max_tokens), the most \
             the harness allows: answer through the hand-off (--provider external), which has no \
             such limit",
            thousands(limit)
        );
    }
    format!(
        "{prefix}: {REPLY_CUT_SHORT} at the reply limit of {} tokens (max_tokens): set \
         max_tokens = {more} under {table} in {file} and run again, or answer through the \
         hand-off (--provider external), which has no such limit",
        thousands(limit)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at() -> Setting {
        Setting {
            table: "[llm] (or [llm.migrate], for this stage alone)".into(),
            file: "harness.toml".into(),
        }
    }

    #[test]
    fn the_estimate_runs_from_one_c_character_to_1_7_rust() {
        // 44,000 C characters: 11,000 tokens at the fewest, 24,934 at most.
        assert_eq!(
            estimate(44_000),
            Estimate {
                low: 11_000,
                high: 24_934
            }
        );
        assert_eq!(estimate(0), Estimate { low: 0, high: 0 });
        // 3 characters of C: 5.1 of Rust, rounded up, is 2 tokens at most.
        assert_eq!(estimate(3), Estimate { low: 0, high: 2 });
        assert_eq!(tokens_at_most(7), 3);
    }

    #[test]
    fn headers_are_not_the_pieces_own_c() {
        assert!(is_header("src/zopfli/deflate.h"));
        assert!(!is_header("src/zopfli/deflate.c"));
        assert!(!is_header("Makefile"));
    }

    #[test]
    fn nothing_is_said_while_the_most_fits() {
        // 14,456 C characters: 24,576 Rust at most, 8,192 tokens.
        let c = 14_456;
        assert_eq!(estimate(c).high, 8192);
        assert_eq!(first_reply("u", estimate(c), 8192, &at()), Reply::Fits);
        // One character more: it may not fit.
        assert_eq!(estimate(c + 1).high, 8193);
        assert!(matches!(
            first_reply("u", estimate(c + 1), 8192, &at()),
            Reply::MayNotFit(_)
        ));
    }

    #[test]
    fn a_warning_while_the_fewest_fits_and_a_refusal_past_it() {
        // low = c × 10 / 40: c = 32,768 → 8,192 tokens at the fewest.
        let just = estimate(32_768 + 3);
        assert_eq!(just.low, 8192);
        let Reply::MayNotFit(line) = first_reply("u042-big", just, 8192, &at()) else {
            panic!("not a warning");
        };
        assert_eq!(
            line,
            "migrate: u042-big's Rust may be about 8,000 to 19,000 tokens, and this model's \
             reply stops at 8,192 tokens (max_tokens): the reply may be cut short. To be safe, \
             set max_tokens = 20480 under [llm] (or [llm.migrate], for this stage alone) in \
             harness.toml, or answer through the hand-off (--provider external), which has no \
             such limit"
        );
        let over = estimate(32_768 + 4);
        assert_eq!(over.low, 8193);
        let Reply::CannotFit(words) = first_reply("u042-big", over, 8192, &at()) else {
            panic!("not a refusal");
        };
        assert_eq!(
            words,
            "u042-big's Rust will be about 8,000 to 19,000 tokens, and this model's reply stops \
             at 8,192 tokens (max_tokens): the reply would be cut short, so nothing was sent. To \
             translate it, set max_tokens = 20480 under [llm] (or [llm.migrate], for this stage \
             alone) in harness.toml, or answer through the hand-off (--provider external), which \
             has no such limit"
        );
    }

    #[test]
    fn the_value_offered_is_capped_at_the_ceiling() {
        // The fewest fits under the ceiling, the most does not.
        let est = Estimate {
            low: 40_000,
            high: 70_000,
        };
        let Reply::CannotFit(words) = first_reply("u", est, 8192, &at()) else {
            panic!("not a refusal");
        };
        assert!(words.contains("set max_tokens = 65536 under"), "{words}");
    }

    #[test]
    fn past_the_ceiling_no_limit_would_do() {
        // The fewest at the ceiling itself: it may still fit.
        let at_ceiling = Estimate {
            low: 65_536,
            high: 111_000,
        };
        let Reply::MayNotFit(_) = first_reply("u", at_ceiling, 65_536, &at()) else {
            panic!("not a warning at the ceiling");
        };
        let past = estimate(65_537 * 4);
        assert_eq!(past.low, 65_537);
        let Reply::CannotFit(words) = first_reply("u", past, 65_536, &at()) else {
            panic!("not a refusal");
        };
        assert_eq!(
            words,
            "u's Rust will be about 66,000 to 149,000 tokens: too large for one reply from a \
             model reached with a reply limit, which is at most 65,536 tokens. Nothing was \
             sent. The chat and the hand-off (--provider external) have no such limit"
        );
    }

    #[test]
    fn a_cut_short_answer_names_the_setting_and_a_value_to_try() {
        // The cockpit keeps this line for the try's card by its opening
        // words, after the command's name: the shared constant.
        for limit in [8192, 65_536] {
            assert!(limit_line("migrate", limit, &at())
                .starts_with(&format!("migrate: {REPLY_CUT_SHORT}")));
        }
        assert_eq!(
            limit_line("migrate", 8192, &at()),
            "migrate: the model's answer was cut short at the reply limit of 8,192 tokens \
             (max_tokens): set max_tokens = 16384 under [llm] (or [llm.migrate], for this stage \
             alone) in harness.toml and run again, or answer through the hand-off (--provider \
             external), which has no such limit"
        );
        assert_eq!(
            limit_line("migrate", 65_536, &at()),
            "migrate: the model's answer was cut short at the reply limit of 65,536 tokens \
             (max_tokens), the most the harness allows: answer through the hand-off \
             (--provider external), which has no such limit"
        );
    }

    /// A test program's reply cut short: its own stage's table and the mapped
    /// tool's own file, and never a value above the most there is.
    #[test]
    fn a_cut_short_test_program_names_its_own_table_the_tools_file_and_no_more_than_the_most() {
        let root = std::path::PathBuf::from("/nowhere/project");
        // Any project's settings: only its folder and its tool are read.
        let any = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../targets/zopfli");
        let mut ctx = TargetContext {
            ledger: root.join("migration"),
            root,
            tool: None,
            config: harness_core::config::TargetConfig::load(&any).unwrap(),
        };
        let own = MigrateSection {
            provider: None,
            model: None,
            max_tokens: Some(40_000),
            max_repairs: None,
            promote_on_green: None,
        };
        let line = |ctx: &TargetContext, stage| {
            limit_line("gen-driver", 40_000, &setting(ctx, "driver", stage))
        };
        assert_eq!(
            line(&ctx, Some(&own)),
            "gen-driver: the model's answer was cut short at the reply limit of 40,000 tokens \
             (max_tokens): set max_tokens = 65536 under [llm.driver] in harness.toml and run \
             again, or answer through the hand-off (--provider external), which has no such limit"
        );
        ctx.tool = Some("t-cli".into());
        ctx.ledger = ctx.root.join("migration/tools/t-cli");
        for (stage, table) in [
            (Some(&own), "[llm.driver]"),
            (None, "[llm] (or [llm.driver], for this stage alone)"),
        ] {
            let said = line(&ctx, stage);
            assert!(
                said.contains(&format!(
                    "set max_tokens = 65536 under {table} in migration/tools/t-cli/harness.toml \
                     and run again"
                )),
                "{said}"
            );
        }
    }
}
