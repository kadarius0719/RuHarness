//! The project's word on what `__FILE__` is in the judge's builds.
//!
//! The judge has the compiler take the project's folder out of it (the
//! oracle's `file_names`), so that it is the same on every computer. C can
//! count on the full path all the same, in ways nobody foresaw: it finds a
//! file by it, or skips as many letters of it as its build says the folder
//! has. `[oracle] full_file_paths = true` gives such a project its full paths
//! back, in every build, and the questions say so.

use crate::config::TargetConfig;

/// The key of `[oracle]`.
pub const SETTING: &str = "full_file_paths";

/// The entry of a record's `inputs.toolchain` that was made with the
/// setting on. One made without it holds none, and keeps its bytes.
pub const ENTRY: &str = "__FILE__: the full path of each file";

/// The setting of `config`: off unless it is written. `Err` is one sentence;
/// [`TargetConfig::load`] refuses such a file.
pub fn full_paths(config: &TargetConfig) -> Result<bool, String> {
    match config.oracle.get(SETTING) {
        None => Ok(false),
        Some(toml::Value::Boolean(on)) => Ok(*on),
        Some(_) => Err(format!(
            "[oracle] {SETTING} must be true or false, without quotes"
        )),
    }
}

/// Whether the record that holds `toolchain` was made with the setting other
/// than `now`.
pub fn changed(toolchain: &[String], now: bool) -> bool {
    toolchain.iter().any(|t| t == ENTRY) != now
}

/// The line after a failed compile of the project's C, `config` being the
/// file the setting goes in ([`crate::memory_checker::config_rel`]).
pub fn way_on(config: &str) -> String {
    format!(
        "If the C names itself with __FILE__ in a way the tool did not see, try {SETTING} = true \
         under [oracle] in {config}: __FILE__ is then the full path of each file, not its path \
         from the project's folder."
    )
}

/// The line [`way_on`] wrote at the end of a compiler's `words`.
pub fn way_on_in(words: &str) -> Option<&str> {
    let last = words.trim_end().lines().last()?;
    (last.starts_with("If the C names itself") && last.contains(SETTING)).then_some(last)
}

/// `said`, a few of the lines of a compiler's `words`, with the line
/// [`way_on`] wrote at their end, if there is one that is not in it.
pub fn kept(said: String, words: &str) -> String {
    match way_on_in(words) {
        Some(line) if !said.contains(line) => format!("{said}\n{line}"),
        _ => said,
    }
}

/// [`kept`] for a sentence that is shown on one line.
pub fn kept_on_the_line(said: String, words: &str) -> String {
    kept(said, words).replace('\n', ". ")
}

/// How the check of a test program begins when its output holds the project's
/// folder ([`says_the_folder`]).
pub const FOLDER_LEAD_IN: &str =
    "what the test program prints holds the project's folder on this computer";

/// Whether a check's `detail` says that the test program's output holds the
/// project's folder, and so depends on where the project sits.
pub fn says_the_folder(detail: &str) -> bool {
    detail.starts_with(FOLDER_LEAD_IN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setting_is_true_or_false() {
        let of = |line: &str| {
            let text = format!(
                "schema_version = 1\n[target]\nname = \"t\"\nsource_dir = \"src\"\n[oracle]\n{line}"
            );
            full_paths(&toml::from_str(&text).expect("a file"))
        };
        assert_eq!(of(""), Ok(false));
        assert_eq!(of("full_file_paths = true"), Ok(true));
        assert_eq!(of("full_file_paths = false"), Ok(false));
        assert!(of("full_file_paths = \"true\"")
            .unwrap_err()
            .contains("true or false"));
        let with = [ENTRY.to_string()];
        assert!(changed(&with, false) && changed(&[], true));
        assert!(!changed(&with, true) && !changed(&[], false));
    }

    #[test]
    fn the_way_on_is_found_at_the_end_of_what_the_compiler_said() {
        let line = way_on("harness.toml");
        assert_eq!(
            way_on_in(&format!("x.c:1: error\n{line}\n")),
            Some(line.as_str())
        );
        assert_eq!(way_on_in("x.c:1: error"), None);
        // Kept with the few lines a message shows, and once.
        let words = format!("x.c:1: error\n{line}");
        assert_eq!(kept("x.c:1: error".into(), &words), words);
        assert_eq!(kept(words.clone(), &words), words);
        assert_eq!(kept("error".into(), "error"), "error");
    }
}
