//! The cockpit's adoption dialog (docs/PROJECT-MAP-DESIGN.md §3.7): a
//! target whose ledger was made elsewhere is asked about once, before the
//! terminal is taken — the same question as the CLI's `--adopt`, saying what
//! adopting does. Only a typed `y` adopts; an empty line (a held Enter),
//! anything else or the end of input leaves the folder untouched.

use std::io::{BufRead, Write};
use std::path::Path;

/// The question in three plain lines — the start's and the in-cockpit
/// dialog's alike (the whole-journey check, item 11): what the folder
/// holds, what adopting means, what it removes and what comes next. No
/// command is named (the owner's rule, 2026-12-15): the person may never
/// have typed one. The rest is the card.
pub fn short_words() -> Vec<String> {
    vec![
        "This folder holds results someone made on another computer, or in another copy of \
         the project: pieces moved to Rust, their checks, and the settings that go with them."
            .into(),
        "Adopting means trusting them here: the cockpit may then build and run the code they \
         hold, in its sandbox. Each finished piece is checked again on this computer before it \
         counts — one action re-checks them all."
            .into(),
        "The build folders that came with them are deleted; nothing else changes.".into(),
    ]
}

/// What the start says once the folder is adopted, in the cockpit's words
/// (no command named): trusted, what was deleted, the finished pieces
/// waiting for their check here. `home`: the person's home folder, said
/// as `~`.
pub fn adopted_words(done: &harness_core::adopt::Adoption, home: Option<&Path>) -> Vec<String> {
    let root = crate::rust_program::tilde(&done.root.display().to_string(), home);
    if !done.had_ledger || !done.newly {
        // Nothing came with it, or it was trusted already: the command
        // line's own sentence says which.
        return done
            .describe(None)
            .into_iter()
            .map(|l| l.trim_start_matches("adopt: ").to_string())
            .collect();
    }
    let pieces = |n: usize| format!("{n} piece{}", if n == 1 { "" } else { "s" });
    let mut lines = vec![format!(
        "Adopted: {root} is trusted on this computer ({}, {} finished).",
        pieces(done.units),
        done.verified
    )];
    if !done.deleted.is_empty() {
        lines.push(
            "The build folders that came with it were deleted; what is needed is built again \
             here."
                .into(),
        );
    }
    lines.extend(
        done.asks_again
            .iter()
            .map(|asks| format!("{}. It asks you again: its card says how.", asks.words())),
    );
    lines.extend(done.checker_switches.iter().map(|s| format!("{s}.")));
    match done.verified {
        0 => {}
        1 => lines.push(
            "Its 1 finished piece waits for a check on this computer: the cockpit's Next line \
             offers it."
                .into(),
        ),
        n => lines.push(format!(
            "Its {n} finished pieces wait for a check on this computer: the cockpit's Next line \
             offers to re-check them all in one go."
        )),
    }
    lines
}

/// What adopting does, in full: the card behind the question (`i` in the
/// cockpit, `i` and Enter at the start). `refusal`: the command's own
/// words for the folder's claim, when known.
pub fn card_words(adoption_file: &str, refusal: Option<&str>) -> Vec<String> {
    let mut card = vec![
        "Adopting trusts these results in this folder on this computer from now on; a copy or \
         another checkout of the project is asked again."
            .to_string(),
        "The harness will build and run the code they hold — test programs, Rust, features and \
         workloads — in the sandbox."
            .into(),
        format!(
            "The folder, a fresh random token and the time are recorded in {adoption_file} (the \
             token is also written to migration/.ruharness-adopted, replacing any that came with \
             the folder)."
        ),
        "The build folders that came with them are deleted, in migration/ and in each tool's \
         under migration/tools/: build/, each piece's Rust target/, each try's candidate/target/ \
         and every .promote-*/ — nothing else."
            .into(),
        "What the plan says you allowed a piece to do (read environment variables, handle \
         signals) counts only where you said it: each such piece is named and asks you again \
         here."
            .into(),
        "Each check that came with them is marked \"not made in this folder on this computer\" until the judge \
         runs it here: the Next line offers to re-check every finished piece in one go."
            .into(),
    ];
    if let Some(r) = refusal {
        card.push(format!("In detail: {r}."));
    }
    card
}

/// The card as the terminal prints it: each line an indented dash item.
fn card_text(adoption_file: &str, refusal: &str) -> String {
    card_words(adoption_file, Some(refusal))
        .iter()
        .map(|l| format!("  - {l}\n"))
        .collect()
}

/// The start's question after the three lines: what each answer does.
const QUESTION: &str = "Adopt this folder? Type y and Enter to adopt it. Anything else leaves it \
                        as it is, and the cockpit does not open. (i and Enter: what adopting \
                        does, in full.) ";

/// Ask whether to adopt the target at `target`, whose ledger `refusal`
/// describes (the folder and what it claims, [`harness_core::adopt::
/// made_elsewhere`]), on `input`/`output`; adopt it on a `y`. `i` prints
/// the card and asks again. `Ok(true)` when the folder is now trusted;
/// `Ok(false)` when the person declined; `Err` is a reason in words (the
/// project's own `migration/`, an unwritable adoption file). `tool` is the
/// mapped tool the cockpit opens (the lines after adopting name no command,
/// so it is not needed there).
pub fn ask(
    target: &Path,
    tool: Option<&str>,
    refusal: &str,
    input: &mut dyn BufRead,
    output: &mut dyn Write,
) -> Result<bool, String> {
    let file = harness_core::adopt::adoption_file()
        .map(|p| p.display().to_string())
        .map_err(|e| e.to_string())?;
    let say = |output: &mut dyn Write, text: &str| {
        output
            .write_all(text.as_bytes())
            .and_then(|()| output.flush())
            .map_err(|e| format!("the terminal: {e}"))
    };
    say(
        output,
        &format!("{}\n\n{QUESTION}", short_words().join("\n")),
    )?;
    let mut line = String::new();
    loop {
        line.clear();
        input
            .read_line(&mut line)
            .map_err(|e| format!("the terminal: {e}"))?;
        if matches!(line.trim(), "i" | "I") {
            say(
                output,
                &format!("\n{}\n{QUESTION}", card_text(&file, refusal)),
            )?;
            continue;
        }
        break;
    }
    if !matches!(line.trim(), "y" | "Y") {
        say(
            output,
            "Not adopted; nothing was changed. Start the cockpit again and type y when you want \
             to adopt it.\n",
        )?;
        return Ok(false);
    }
    let done = harness_core::adopt::adopt(target).map_err(|e| e.to_string())?;
    let _ = tool;
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    for l in adopted_words(&done, home.as_deref()) {
        say(output, &format!("{l}\n"))?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dialog_says_what_adopting_does_and_adopts_only_on_y() {
        harness_core::adopt::testing::adoption_file();
        let dir = std::env::temp_dir().join(format!(
            "harness-tui-adoption-{}-{}",
            std::process::id(),
            harness_core::hash::random_hex(4)
        ));
        crate::testutil::register(&dir);
        let m = dir.join("migration");
        std::fs::create_dir_all(m.join("build/x")).unwrap();
        std::fs::write(m.join("plan.toml"), "schema_version = 1\n").unwrap();
        let harness_core::Error::NotAdopted {
            root,
            units,
            verified,
        } = harness_core::adopt::check(&dir).unwrap_err()
        else {
            panic!("not the refusal");
        };
        let refusal = harness_core::adopt::made_elsewhere(&root, units, verified);
        for declined in ["\n", "yes please\n", "", "i\nno\n"] {
            let mut out = Vec::new();
            let adopted = ask(&dir, None, &refusal, &mut declined.as_bytes(), &mut out).unwrap();
            assert!(!adopted);
            let text = String::from_utf8(out).unwrap();
            // Three plain lines first, then the question (the whole-journey
            // check, item 11): no "ledger", no "verdict".
            assert!(
                text.starts_with(&format!(
                    "{}\n\nAdopt this folder?",
                    short_words().join("\n")
                )),
                "{text}"
            );
            assert_eq!(short_words().len(), 3);
            for word in ["ledger", "verdict"] {
                assert!(!text.contains(word), "{word}: {text}");
            }
            // Only the cockpit's own way: no `--adopt` to add.
            assert!(!text.contains("--adopt"), "{text}");
            // The rest is the card, printed on `i`.
            let card = declined.starts_with('i');
            assert_eq!(
                text.contains(&format!(
                    "{}: this folder already holds migration results made elsewhere (0 units, \
                     0 verified).",
                    root.display()
                )),
                card,
                "{text}"
            );
            if card {
                assert!(
                    text.contains(
                        "the code they hold — test programs, Rust, features and workloads — in \
                         the sandbox"
                    ),
                    "{text}"
                );
                assert!(
                    text.contains("in each tool's under migration/tools/"),
                    "{text}"
                );
                assert!(
                    text.contains(
                        "is marked \"not made in this folder on this computer\" until the judge"
                    ),
                    "{text}"
                );
                assert!(
                    text.contains("re-check every finished piece in one go"),
                    "{text}"
                );
                assert!(text.contains("another checkout of the project is asked again"));
            }
            // Declining names the way back; no command is named anywhere
            // (the owner's rule, 2026-12-15).
            assert!(
                text.contains("Start the cockpit again and type y when you want to adopt it."),
                "{text}"
            );
            assert!(
                text.contains("Anything else leaves it as it is, and the cockpit does not open."),
                "{text}"
            );
            assert!(!text.contains('`'), "{text}");
            assert!(!text.contains("harness verify"), "{text}");
            assert!(harness_core::adopt::check(&dir).is_err());
            assert!(m.join("build").exists());
        }
        let mut out = Vec::new();
        assert!(ask(&dir, None, &refusal, &mut "y\n".as_bytes(), &mut out).unwrap());
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("Adopted: "), "{text}");
        assert!(!text.contains('`'), "{text}");
        harness_core::adopt::check(&dir).unwrap();
        assert!(!m.join("build").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// After a yes, in the cockpit's words: what is trusted, what was
    /// deleted, and the finished pieces waiting for their check here —
    /// never a command.
    #[test]
    fn the_lines_after_adopting_name_no_command() {
        let done = harness_core::adopt::Adoption {
            root: "/home/p/cmark".into(),
            newly: true,
            had_ledger: true,
            deleted: vec!["/home/p/cmark/migration/build".into()],
            units: 19,
            verified: 18,
            stated_config: false,
            asks_again: vec![harness_core::adopt::AsksAgain {
                case: None,
                tool: Some("t-x".into()),
                piece: "u-io".into(),
                permission: harness_core::allowed::Permission::Signals,
            }],
            checker_switches: Vec::new(),
        };
        let asked = "u-io: no test ever sends a signal; the plan says this was allowed, but no yes of yours is recorded on this computer: \
                     its C says what happens when a signal arrives, or raises one. It asks you \
                     again: its card says how.";
        assert!(adopted_words(&done, None).iter().any(|l| l == asked));
        let done = harness_core::adopt::Adoption {
            asks_again: Vec::new(),
            ..done
        };
        assert_eq!(
            adopted_words(&done, Some(Path::new("/home/p"))),
            [
                "Adopted: ~/cmark is trusted on this computer (19 pieces, 18 finished).",
                "The build folders that came with it were deleted; what is needed is built again \
                 here.",
                "Its 18 finished pieces wait for a check on this computer: the cockpit's Next \
                 line offers to re-check them all in one go.",
            ]
        );
    }
}
