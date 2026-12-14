//! A hand-off's reply sent in parts: a chat model's single tool call has an
//! output limit of its own, far below the 512 KiB an answer may be, so a
//! long reply comes as several `harness_answer` calls — `more: true` and
//! `part` from 1 on each part but the last, the last without `more` — and is
//! joined exactly as sent, nothing added at a seam.
//!
//! The rules are one function, [`step`], shared by harness-mcp (which holds
//! the parts of a hand-off it posed) and the cockpit (which holds the parts
//! of its chat's hand-offs): both hold them in memory only, on the hand-off
//! they belong to, never in a file (docs/CHAT-PANE-DESIGN.md §4.4).

/// What is held of one hand-off's reply.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Held {
    /// The parts held, counted from 1 (0: none).
    pub parts: u64,
    /// Their text, joined exactly as sent.
    pub text: String,
}

/// What a call does with what is held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// A part with `more: true`: hold this (what was held, replaced).
    Hold(Held),
    /// The last call: the whole reply, to answer with as one. `fresh`: it
    /// starts the reply over (nothing held, or `part: 1`), so anything
    /// held is dropped.
    Whole {
        /// The whole reply.
        text: String,
        /// It did not use what was held.
        fresh: bool,
    },
}

/// The words for what is held and what to send next.
pub fn held_words(held: &Held) -> String {
    if held.parts == 0 {
        "nothing of this reply is held: send part 1 (with `more: true`) first, or the whole \
         reply in one call without `more` and `part`"
            .to_string()
    } else {
        format!(
            "{} ({} bytes) of this reply {} held: send part {}, or part 1 to start the reply over",
            parts_words(held.parts),
            held.text.len(),
            if held.parts == 1 { "is" } else { "are" },
            held.parts + 1
        )
    }
}

fn parts_words(n: u64) -> String {
    if n == 1 {
        "1 part".to_string()
    } else {
        format!("{n} parts")
    }
}

/// The sentence a held part answers with: what to send next.
pub fn next_words(held: &Held) -> String {
    format!(
        "send part {}; send the last part without `more`",
        held.parts + 1
    )
}

/// One `harness_answer` call (`more`, `part`, `text`) against what is held
/// of its hand-off's reply, the reply at most `max` bytes: what it does, or
/// the refusal's sentence (what is held then stays as it was).
pub fn step(
    held: &Held,
    more: bool,
    part: Option<u64>,
    text: &str,
    max: usize,
) -> Result<Step, String> {
    if part == Some(0) {
        return Err(format!("parts are counted from 1; {}", held_words(held)));
    }
    if more {
        let Some(part) = part else {
            return Err(format!(
                "a part sent with `more: true` needs its number, `part`; {}",
                held_words(held)
            ));
        };
        if text.is_empty() {
            return Err(format!(
                "part {part} is empty: a part carries some of the reply; {}",
                held_words(held)
            ));
        }
        let base = if part == 1 {
            ""
        } else if part == held.parts + 1 {
            held.text.as_str()
        } else {
            return Err(held_words(held));
        };
        if base.len() + text.len() > max {
            return Err(too_long(held, part, base.len() + text.len(), max));
        }
        return Ok(Step::Hold(Held {
            parts: part,
            text: format!("{base}{text}"),
        }));
    }
    match part {
        None | Some(1) if part.is_some() || held.parts == 0 => Ok(Step::Whole {
            text: text.to_string(),
            fresh: true,
        }),
        None => Err(format!(
            "{} of this reply {} held: send the last as part {}, or pass part 1 to send the \
             whole reply anew",
            parts_words(held.parts),
            if held.parts == 1 { "is" } else { "are" },
            held.parts + 1
        )),
        Some(n) if held.parts > 0 && n == held.parts + 1 => {
            if text.is_empty() {
                return Err(format!(
                    "the last part is empty: it carries the end of the reply; {}",
                    held_words(held)
                ));
            }
            let total = held.text.len() + text.len();
            if total > max {
                return Err(too_long(held, n, total, max));
            }
            Ok(Step::Whole {
                text: format!("{}{text}", held.text),
                fresh: false,
            })
        }
        Some(_) => Err(held_words(held)),
    }
}

fn too_long(held: &Held, part: u64, total: usize, max: usize) -> String {
    format!(
        "with part {part} the reply would be {total} bytes, over the {max} a reply may be: part \
         {part} is not taken; {}",
        held_words(held)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAX: usize = 100;

    fn held(parts: u64, text: &str) -> Held {
        Held {
            parts,
            text: text.into(),
        }
    }

    #[test]
    fn parts_are_held_in_order_and_joined_exactly() {
        let h = Held::default();
        let Ok(Step::Hold(h)) = step(&h, true, Some(1), "ab", MAX) else {
            panic!()
        };
        let Ok(Step::Hold(h)) = step(&h, true, Some(2), "é", MAX) else {
            panic!()
        };
        assert_eq!(h, held(2, "abé"));
        assert_eq!(
            step(&h, false, Some(3), "\ncd", MAX),
            Ok(Step::Whole {
                text: "abé\ncd".into(),
                fresh: false
            })
        );
    }

    #[test]
    fn part_one_starts_over_and_nothing_held_is_a_whole_reply() {
        let h = held(2, "abcd");
        assert_eq!(
            step(&h, true, Some(1), "x", MAX),
            Ok(Step::Hold(held(1, "x")))
        );
        let whole = Ok(Step::Whole {
            text: "x".into(),
            fresh: true,
        });
        assert_eq!(step(&h, false, Some(1), "x", MAX), whole);
        assert_eq!(step(&Held::default(), false, None, "x", MAX), whole);
        assert_eq!(step(&Held::default(), false, Some(1), "x", MAX), whole);
    }

    #[test]
    fn every_refusal_says_what_is_held_and_what_to_send() {
        let h = held(2, "abcd");
        let held_now =
            "2 parts (4 bytes) of this reply are held: send part 3, or part 1 to start the reply over";
        for (more, part) in [
            (true, Some(2)),
            (true, Some(4)),
            (false, Some(2)),
            (false, Some(5)),
        ] {
            assert_eq!(
                step(&h, more, part, "x", MAX),
                Err(held_now.into()),
                "{more} {part:?}"
            );
        }
        assert_eq!(
            step(&h, false, None, "x", MAX),
            Err(
                "2 parts of this reply are held: send the last as part 3, or pass part 1 to \
                 send the whole reply anew"
                    .into()
            )
        );
        assert_eq!(
            step(&held(1, "a"), false, None, "x", MAX).unwrap_err(),
            "1 part of this reply is held: send the last as part 2, or pass part 1 to send the \
             whole reply anew"
        );
        let none = step(&Held::default(), false, Some(2), "x", MAX).unwrap_err();
        assert!(
            none.starts_with("nothing of this reply is held: send part 1"),
            "{none}"
        );
        assert!(step(&Held::default(), true, Some(2), "x", MAX)
            .unwrap_err()
            .starts_with("nothing of this reply is held"));
        assert!(step(&h, true, None, "x", MAX)
            .unwrap_err()
            .starts_with("a part sent with `more: true` needs its number"));
        assert!(step(&h, true, Some(0), "x", MAX)
            .unwrap_err()
            .starts_with("parts are counted from 1"));
        assert!(step(&h, true, Some(3), "", MAX)
            .unwrap_err()
            .starts_with("part 3 is empty"));
        assert!(step(&h, false, Some(3), "", MAX)
            .unwrap_err()
            .starts_with("the last part is empty"));
    }

    #[test]
    fn the_total_is_bounded_and_the_part_that_crosses_it_is_not_taken() {
        let h = held(1, &"a".repeat(60));
        let e = step(&h, true, Some(2), &"b".repeat(41), MAX).unwrap_err();
        assert!(
            e.starts_with("with part 2 the reply would be 101 bytes, over the 100"),
            "{e}"
        );
        assert!(
            e.ends_with("send part 2, or part 1 to start the reply over"),
            "{e}"
        );
        assert!(step(&h, false, Some(2), &"b".repeat(41), MAX).is_err());
        assert!(step(&h, true, Some(2), &"b".repeat(40), MAX).is_ok());
        assert!(step(&h, true, Some(1), &"b".repeat(101), MAX).is_err());
        assert_eq!(
            next_words(&held(2, "ab")),
            "send part 3; send the last part without `more`"
        );
    }
}
