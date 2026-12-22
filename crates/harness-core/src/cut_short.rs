//! A handed-off answer that was cut short: how that is told, where the
//! answer is, and the words that say what to do about it, which the command
//! line and the cockpit share.
//!
//! No reply limit cuts a handed-off answer
//! ([`crate::config::harness_calls_the_model`]), so no setting mends it, and
//! `max_tokens` is part of every piece's question: another number would
//! leave every other waiting question and kept answer behind. The way out
//! touches the one piece: its command with `--retry`
//! ([`crate::waiting::ask_again`]) puts the cut answer aside, with its try,
//! and asks this piece's question again.

use crate::attempts::AttemptRecord;
use crate::ledger::Ledger;
use crate::traits::{CompletionRequest, CompletionResponse, StopKind};
use std::path::PathBuf;

/// An answer whose reported output comes within this many tokens of the
/// request's limit is taken for one cut there, where there is one.
pub const TOKEN_CAP_MARGIN: u32 = 8;

/// The backtick count when `line` is an opening fence: column 0, ≥ 3
/// backticks, then an info string free of backticks.
pub fn fence_open(line: &str) -> Option<usize> {
    let ticks = line.chars().take_while(|c| *c == '`').count();
    (ticks >= 3 && !line[ticks..].contains('`')).then_some(ticks)
}

/// True when `line` closes a fence of `ticks` backticks: exactly that many
/// backticks at column 0, nothing else but trailing blanks.
pub fn is_fence_close(line: &str, ticks: usize) -> bool {
    let line = line.trim_end();
    line.len() == ticks && line.chars().all(|c| c == '`')
}

/// `text` without the `<think>…</think>` spans a local model starts with; an
/// unclosed one is an error in words.
pub fn strip_leading_think(text: &str) -> Result<&str, String> {
    const OPEN: &str = "<think>";
    const CLOSE: &str = "</think>";
    let mut body = text;
    while let Some(rest) = body.trim_start().strip_prefix(OPEN) {
        match rest.find(CLOSE) {
            Some(end) => body = &rest[end + CLOSE.len()..],
            None => return Err("the output ended inside an unclosed <think> span".into()),
        }
    }
    Ok(body)
}

/// Whether `answer` itself says or shows that it is not whole, whatever
/// count it reports: its stop reason, or a text that ends inside a code
/// block or a thought. The parser of answers (harness-llm's `emission`)
/// reads the same way; a test there holds the two together.
pub fn shows_a_cut(answer: &CompletionResponse) -> bool {
    if answer.stop() != StopKind::EndTurn {
        return true;
    }
    let text = answer.text.replace("\r\n", "\n");
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let Ok(body) = strip_leading_think(text) else {
        return true;
    };
    let mut open: Option<usize> = None;
    for line in body.split('\n') {
        open = match open {
            None => fence_open(line),
            Some(ticks) if is_fence_close(line, ticks) => None,
            still => still,
        };
    }
    open.is_some()
}

/// The question and the answer of `record`'s last turn, as recorded, and the
/// answer's file ([`crate::waiting::recorded_answer`]).
pub fn last_answer(
    ledger: &Ledger,
    record: &AttemptRecord,
) -> Option<(PathBuf, CompletionRequest, CompletionResponse)> {
    let turn = record.turns.last()?;
    crate::waiting::recorded_answer(ledger, record, (&turn.request_key, &turn.response_hash))
}

/// Whether the answer `record` ended with was judged by another try of
/// `others`, its piece's, whatever this one took it for.
pub fn judged_since(record: &AttemptRecord, others: &[AttemptRecord]) -> bool {
    let Some(last) = record.turns.last() else {
        return false;
    };
    (others.iter().filter(|r| r.id != record.id))
        .flat_map(|r| &r.turns)
        .any(|t| {
            t.request_key == last.request_key
                && t.response_hash == last.response_hash
                && t.result != "truncated"
        })
}

/// blake3 of the fixed text ("system") that every question begins with
/// today: one at a piece's Rust, one at its test program. The texts are
/// harness-llm's, which the cockpit does not hold; a test there keeps these
/// theirs, and says the new one when a text changes.
pub const RULES_TODAY: [&str; 2] = [
    "blake3:272e253e3d942384f2a44fa655107ac8d68c682288c4ba49b9b8e0c05b0acb5d",
    "blake3:8bedea8b72f56680705beaf0855effa9890953ea4fc2b9578cae82c6b42b1697",
];

/// Whether `request`, a question of `record`, begins with the text such a
/// question begins with today. If not, the same command asks another
/// question.
pub fn begins_as_today(record: &AttemptRecord, request: &CompletionRequest) -> bool {
    let stage = usize::from(record.stage.is_some());
    crate::hash::bytes_hash(request.system.as_bytes()) == RULES_TODAY[stage]
}

/// What a hand-off's try that ended as cut short says after "the model's
/// answer was cut short", with `way` the one thing to do (a clause: "run
/// `harness migrate …`", "ask the chat to …").
///
/// An older harness ended a try so for the count alone its writer honestly
/// gave (before 2026-12-22): such an answer is whole, which its text shows,
/// so the words say that instead, and where it is. What `way` does with it
/// depends on whether its question is still the one that is asked today
/// (`same`): then it is judged; else a new question is asked.
pub fn hand_off_words(
    ledger: &Ledger,
    record: &AttemptRecord,
    way: &str,
    same: impl FnOnce(&CompletionRequest) -> bool,
) -> String {
    let counted = last_answer(ledger, record).filter(|(_, request, answer)| {
        let limit = request.max_tokens.saturating_sub(TOKEN_CAP_MARGIN);
        answer.output_tokens >= u64::from(limit) && !shows_a_cut(answer)
    });
    let Some((file, request, answer)) = counted else {
        return format!(
            "it stops before its end, or whoever wrote it says so. No reply limit cut it: a \
             handed-off answer has none. To ask again, {way}: the cut answer is put aside, kept \
             with its try, and no other piece's question changes"
        );
    };
    let file = file.strip_prefix(ledger.root()).unwrap_or(&file);
    let file = crate::text::safe_line(&file.display().to_string());
    let then = if same(&request) {
        format!("To have it judged, {way}: no model is asked")
    } else {
        format!(
            "The question has changed since, so this answer is not judged any more, and stays \
             where it is. To ask the question of today, {way}"
        )
    };
    format!(
        "an earlier harness cut it off, for its count of {} tokens at a limit of {}, and never \
         judged it. The answer itself looks whole: it is in {file}. {then}",
        answer.output_tokens, request.max_tokens,
    )
}
