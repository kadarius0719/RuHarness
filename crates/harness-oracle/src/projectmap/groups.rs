//! The groups a project map is shown in (the cockpit's Project view and
//! `harness project map`'s printed lines): every program the map offers,
//! every file holding a `main` that did not compile and every library falls
//! in exactly one group, by the kind the map guesses from its first folder
//! ([`KindGuess`]). The likely programs are shown in full; the project's own
//! tests, examples and benchmarks are folded into one line each until the
//! person asks for them.
//!
//! A guess, never a decision: a likely program that did not build stays in
//! plain sight (it may be the very program the person wants), and nothing
//! in a folded group is hidden from the map file or the `--json` events.

use super::closure::KindGuess;

/// One group of what the map found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    /// Guessed a tool: not in a test, example or benchmark folder.
    Likely,
    /// In a test folder (`tests/`, `fuzz/`, `fuzzing/`, …).
    Tests,
    /// In an example folder (`examples/`, `samples/`, `demo/`, …).
    Examples,
    /// In a benchmark folder (`bench/`, `benchmarks/`, …).
    Benchmarks,
}

impl Group {
    /// The folded groups, in the order they are shown.
    pub const FOLDED: [Group; 3] = [Group::Tests, Group::Examples, Group::Benchmarks];

    /// The group of a guess.
    pub fn of_guess(guess: KindGuess) -> Group {
        match guess {
            KindGuess::Tool => Group::Likely,
            KindGuess::Test => Group::Tests,
            KindGuess::Example => Group::Examples,
            KindGuess::Benchmark => Group::Benchmarks,
        }
    }

    /// The group of a guess as the map file spells it (`tool`, `test`,
    /// `example`, `benchmark`); any other word is a likely program (shown,
    /// never folded away).
    pub fn of_word(word: &str) -> Group {
        match word {
            "test" => Group::Tests,
            "example" => Group::Examples,
            "benchmark" => Group::Benchmarks,
            _ => Group::Likely,
        }
    }

    /// The group of a file by its relative path (a file that did not
    /// compile, a library's first file): the guess the map makes for a
    /// program at that path.
    pub fn of_path(path: &str) -> Group {
        Group::of_guess(KindGuess::of(path))
    }

    /// Its name on a folded row: `Tests`, `Examples`, `Benchmarks`
    /// (`Programs` for the likely ones).
    pub fn title(self) -> &'static str {
        match self {
            Group::Likely => "Programs",
            Group::Tests => "Tests",
            Group::Examples => "Examples",
            Group::Benchmarks => "Benchmarks",
        }
    }

    /// Its name in a sentence: `tests`, `examples`, `benchmarks`
    /// (`programs`).
    pub fn plural(self) -> &'static str {
        match self {
            Group::Likely => "programs",
            Group::Tests => "tests",
            Group::Examples => "examples",
            Group::Benchmarks => "benchmarks",
        }
    }

    /// The kind of folder it stands for: `test`, `example`, `benchmark`
    /// (`other` for the likely ones).
    pub fn folder_kind(self) -> &'static str {
        match self {
            Group::Likely => "other",
            Group::Tests => "test",
            Group::Examples => "example",
            Group::Benchmarks => "benchmark",
        }
    }
}

/// The first folders of `paths`, each once in sorted order, written as
/// `tests/`: where a group's files are.
pub fn first_folders<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut folders: Vec<String> = paths
        .into_iter()
        .filter_map(|p| p.split_once('/').map(|(first, _)| format!("{first}/")))
        .collect();
    folders.sort();
    folders.dedup();
    folders
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_guess_has_one_group() {
        for (path, group) in [
            ("test.c", Group::Likely),
            ("src/main.c", Group::Likely),
            ("tests/a.c", Group::Tests),
            ("fuzzing/afl.c", Group::Tests),
            ("Examples/e.c", Group::Examples),
            ("demo/d.c", Group::Examples),
            ("benchmark/b.c", Group::Benchmarks),
        ] {
            assert_eq!(Group::of_path(path), group, "{path}");
            assert_eq!(
                Group::of_word(KindGuess::of(path).as_str()),
                group,
                "{path}"
            );
        }
        // A word the map does not write is never folded away.
        assert_eq!(Group::of_word(""), Group::Likely);
        assert_eq!(Group::of_word("other"), Group::Likely);
    }

    #[test]
    fn first_folders_are_named_once_in_order() {
        assert_eq!(
            first_folders(["tests/a.c", "fuzzing/b.c", "tests/unity/c.c", "top.c"]),
            ["fuzzing/", "tests/"]
        );
    }
}
