//! Every key a pane takes is in the list `?` shows for it. (NAV-005)
//!
//! The lists are written by hand, beside the code that handles the keys.
//! This reads both from the source: each key a handler matches must stand
//! in the key column of the help that `?` shows for that pane, or in the
//! one shown under every view.

mod common;

use std::path::Path;

use common::Folder;

/// A handler, the file it is in, and the help `?` shows while it has the
/// keys. Every view's own help is shown with the help for everywhere.
const PANES: &[(&str, &str, &[&str])] = &[
    ("tui/app/world.rs", "on_world_key", &["HELP_TREE", "HELP_SHEET"]),
    ("tui/app/world.rs", "on_tree_key", &["HELP_TREE"]),
    ("tui/app/world.rs", "on_sheet_key", &["HELP_SHEET"]),
    ("tui/app/plot.rs", "on_plot_key", &["HELP_PLOT"]),
    ("tui/app/plot.rs", "on_impact_key", &["HELP_IMPACTS"]),
    ("tui/app/draft.rs", "on_draft_key", &["HELP_DRAFT"]),
    ("tui/app/review.rs", "on_review_key", &["HELP_REVIEW"]),
    ("tui/app/run.rs", "on_run_key", &["HELP_RUN"]),
];

fn source(file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(file);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        .replace("\r\n", "\n")
}

/// The body of `fn name`, to its closing brace.
fn body<'a>(source: &'a str, name: &str) -> &'a str {
    let start = source
        .find(&format!("fn {name}("))
        .unwrap_or_else(|| panic!("no fn {name}"));
    let open = start + source[start..].find('{').unwrap();
    let mut depth = 0;
    for (at, c) in source[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return &source[open..open + at];
                }
            }
            _ => {}
        }
    }
    panic!("fn {name} never ends")
}

/// The text of `const NAME: &str = "...";`, in any of the TUI's files.
fn help(name: &str) -> String {
    for file in [
        "tui/app.rs",
        "tui/app/world.rs",
        "tui/app/plot.rs",
        "tui/app/draft.rs",
        "tui/app/review.rs",
        "tui/app/run.rs",
    ] {
        let source = source(file);
        if let Some(start) = source.find(&format!("const {name}: &str = \"")) {
            let text = &source[start..];
            let text = &text[text.find('"').unwrap() + 1..];
            return text[..text.find("\";").unwrap()].to_string();
        }
    }
    panic!("no help called {name}")
}

/// The keys a help names: the first column of each line that lists one,
/// split into its words, as `gg`, `dd`, `Enter` or `Ctrl-d`.
fn keys_named(help: &str) -> Vec<String> {
    help.lines()
        .filter(|line| line.starts_with("  ") && !line.starts_with("   "))
        .flat_map(|line| {
            let line = line.trim_start();
            let column = line.split("   ").next().unwrap_or(line);
            column.split_whitespace().map(str::to_string).collect::<Vec<_>>()
        })
        .collect()
}

/// The keys a handler matches: `KeyCode::Char('x')` and the named keys.
/// An arm that takes any letter, `KeyCode::Char(c)`, names none.
fn keys_taken(body: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let mut rest = body;
    while let Some(at) = rest.find("KeyCode::") {
        rest = &rest[at + "KeyCode::".len()..];
        if let Some(char) = rest.strip_prefix("Char('") {
            let key = match char.strip_prefix('\\') {
                Some(escaped) => escaped.chars().take(1).collect(),
                None => char.chars().take_while(|c| *c != '\'').collect::<String>(),
            };
            keys.push(if key == " " { "Space".to_string() } else { key });
        } else if rest.starts_with("Char(") {
            continue;
        } else {
            let name: String = rest.chars().take_while(char::is_ascii_alphanumeric).collect();
            keys.push(name);
        }
    }
    keys
}

/// Whether `key` is in `named`: as itself, or as the first key of a chord
/// (`d` in `dd`, `z` in `zc`), or by an arrow's letter's other name.
fn is_named(key: &str, named: &[String]) -> bool {
    // Shift-Tab does what Tab does: each view has two panes to go between.
    let others = [
        ("Left", "h"),
        ("Right", "l"),
        ("Up", "k"),
        ("Down", "j"),
        ("BackTab", "Tab"),
    ];
    if let Some((_, other)) = others.iter().find(|(name, _)| *name == key) {
        return is_named(other, named);
    }
    named.iter().any(|word| {
        word == key
            || *word == format!("Ctrl-{key}")
            || (key.chars().count() == 1
                && word.chars().count() <= 3
                && word.starts_with(key)
                && !word.starts_with("Ctrl"))
    })
}

#[test]
fn every_key_a_pane_takes_is_in_the_list_question_mark_shows() {
    let everywhere = keys_named(&help("HELP_EVERYWHERE"));
    let mut missing = Vec::new();
    for (file, handler, helps) in PANES {
        let source = source(file);
        let taken = keys_taken(body(&source, handler));
        assert!(
            !taken.is_empty(),
            "{handler} takes no keys: is it still where this test looks?"
        );
        for help_name in *helps {
            let mut named = keys_named(&help(help_name));
            named.extend(everywhere.iter().cloned());
            for key in &taken {
                // Esc always goes back, and is in no list.
                if key == "Esc" || is_named(key, &named) {
                    continue;
                }
                missing.push(format!("{key} in {handler}, not in {help_name}"));
            }
        }
    }
    // The keys every view takes, before a view's own handler has them: the
    // last match of on_key, up to where it hands the key to the view. A
    // key that acts in some views alone (an arm with `if self.view`) is
    // looked for in those views' lists.
    let app = source("tui/app.rs");
    let on_key = body(&app, "on_key");
    let last = &on_key[on_key.rfind("match (key.code, chord) {").unwrap()..];
    let last = &last[..last.find("// The views act on plain keys only").unwrap()];
    let views = [
        ("View::World", &["HELP_TREE", "HELP_SHEET"][..]),
        ("View::Plot", &["HELP_PLOT", "HELP_IMPACTS"][..]),
        ("View::Draft", &["HELP_DRAFT"][..]),
        ("View::Review", &["HELP_REVIEW"][..]),
        ("View::Run", &["HELP_RUN"][..]),
    ];
    for arm in last.lines().filter(|line| line.contains("KeyCode::")) {
        let acts_in: Vec<&str> = match (arm.find("self.view == "), arm.find("self.view != ")) {
            (Some(at), _) => views
                .iter()
                .filter(|(view, _)| arm[at..].contains(view))
                .flat_map(|(_, helps)| helps.iter().copied())
                .collect(),
            (_, Some(at)) => views
                .iter()
                .filter(|(view, _)| !arm[at..].contains(view))
                .flat_map(|(_, helps)| helps.iter().copied())
                .collect(),
            _ => views.iter().flat_map(|(_, helps)| helps.iter().copied()).collect(),
        };
        for key in keys_taken(arm) {
            for help_name in &acts_in {
                // In Draft and Run, dd only says where it works.
                if key == "d" && matches!(*help_name, "HELP_DRAFT" | "HELP_RUN") {
                    continue;
                }
                let mut named = keys_named(&help(help_name));
                named.extend(everywhere.iter().cloned());
                if key != "Esc" && !is_named(&key, &named) {
                    missing.push(format!("{key} in on_key, not in {help_name}"));
                }
            }
        }
    }

    // The second key of a z chord: zc, zM. The help lists some of these
    // after the words, so any word of it counts.
    let plot = help("HELP_PLOT");
    let words: Vec<&str> = plot.split(|c: char| c.is_whitespace() || c == ';').collect();
    for key in keys_taken(body(&source("tui/app/plot.rs"), "on_z_key")) {
        let chord = format!("z{key}");
        if key != "Esc" && !words.contains(&chord.as_str()) {
            missing.push(format!("{chord} in on_z_key, not in HELP_PLOT"));
        }
    }
    missing.sort();
    missing.dedup();
    assert!(
        missing.is_empty(),
        "keys taken but not listed by ?:\n{}",
        missing.join("\n")
    );
}

#[test]
fn the_reader_takes_a_help_apart_as_it_is_written() {
    let named = keys_named(
        "Title\n\n  j  k             down, up\n  Enter  e         edit\n                   more\n  dd  Ctrl-o       go",
    );
    assert_eq!(named, ["j", "k", "Enter", "e", "dd", "Ctrl-o"]);
    assert!(is_named("d", &named));
    assert!(is_named("Down", &named));
    assert!(!is_named("x", &named));
}

/// The keys are fixed: neither of the files a person sets storypnt up with
/// takes a key. colors.ini refuses a line that would bind one, and so do
/// the story's settings. (NAV-004)
#[test]
fn no_file_or_setting_can_change_a_key() {
    for colors in ["quit = Q\n", "[keys]\nquit = Q\n", "key.q = quit\n", "bind q quit\n"] {
        let problem = storypnt::tui::theme::parse_colors(colors).unwrap_err();
        assert!(problem.starts_with("line "), "{colors:?}: {problem}");
    }

    let folder = Folder::new();
    let story = folder.file("tides.storypnt");
    storypnt::tools::Story::create(&story).unwrap().close().unwrap();
    for key in ["keys", "keymap", "bindings", "quit"] {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_storypnt"))
            .args(["settings", "set"])
            .arg(&story)
            .args([key, "Q"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{key}");
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(said.contains(&format!("no setting called {key}")), "{said}");
    }
}
