//! The layering rule from `src/lib.rs`, checked by reading the source.
//!
//! A face shows a story and asks `tools` to change it. If a face could reach
//! the story file itself, a change could be made with no entry in the change
//! log, and undo would quietly stop being complete.

use std::path::{Path, PathBuf};

fn rust_files(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).expect("the source folder can be listed") {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|ending| ending == "rs") {
            found.push(path);
        }
    }
}

fn sources() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&root, &mut files);
    assert!(files.len() > 5, "the source folder was not found");
    files
        .into_iter()
        .map(|path| {
            let name = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
            (name, std::fs::read_to_string(&path).unwrap())
        })
        .collect()
}

/// The lines of `source` that are code, not comments or documentation.
fn code(source: &str) -> impl Iterator<Item = &str> {
    source.lines().filter(|line| !line.trim_start().starts_with("//"))
}

#[test]
fn faces_reach_the_story_only_through_tools() {
    let faces = |name: &str| {
        name.starts_with("tui/")
            || name.starts_with("mcp/")
            || name.starts_with("lsp/")
            || [
                "cli.rs",
                "main.rs",
                "config_cli.rs",
                "run_cli.rs",
                "tool_cli.rs",
                "allow_cli.rs",
            ]
            .contains(&name)
    };
    let mut checked = 0;
    for (name, source) in sources().iter().filter(|(name, _)| faces(name)) {
        checked += 1;
        for line in code(source) {
            for below in [
                "crate::store",
                "storypnt::store",
                "crate::history::undo",
                "crate::history::redo",
            ] {
                assert!(!line.contains(below), "{name} reaches past tools: {line}");
            }
        }
    }
    assert!(checked >= 5, "the faces were not found");
}

/// The agents' face, and the tools an agent or a talking model is given,
/// hold a `policy::Agent` and nothing else (D-017, AGENT-004, GEN-008): a
/// tool that could name a `Story` could step past the rules.
#[test]
fn the_agents_face_reaches_the_story_only_through_policy() {
    let mut checked = 0;
    let agents = |name: &str| name.starts_with("mcp/") || name.starts_with("toolbox/");
    for (name, source) in sources().iter().filter(|(name, _)| agents(name)) {
        checked += 1;
        for line in code(source) {
            for past in [
                "crate::tools",
                "storypnt::tools",
                "crate::store",
                "crate::history",
                "Story::",
                "&Story",
                "mut Story",
                ": Story",
            ] {
                assert!(!line.contains(past), "{name} reaches past policy: {line}");
            }
        }
    }
    assert!(checked >= 3, "the mcp files were not found");
}

/// storypnt needs the network only to call a hosted model (DIST-007), so
/// nothing else may reach it: the connection lives in `provider/http.rs`,
/// and `provider/mod.rs` holds the agent a stop shuts down. The four wire
/// formats only build requests and read events.
#[test]
fn nothing_but_a_model_call_reaches_the_network() {
    let may_reach_the_network = ["provider/http.rs", "provider/mod.rs"];
    for (name, source) in sources()
        .iter()
        .filter(|(name, _)| !may_reach_the_network.contains(&name.as_str()))
    {
        for line in code(source) {
            for reach in ["std::net", "TcpStream", "UdpSocket", "ureq", "reqwest", "hyper::"] {
                assert!(!line.contains(reach), "{name} reaches the network: {line}");
            }
        }
    }
}

#[test]
fn only_the_store_speaks_sql() {
    for (name, source) in sources().iter().filter(|(name, _)| !name.starts_with("store/")) {
        for line in code(source) {
            assert!(!line.contains("rusqlite"), "{name} uses the database directly: {line}");
        }
    }
}

/// A brief is worked out from the story alone (D-016), and so are the
/// checks' findings (CHECK-006): neither opens a file, reads a clock, runs
/// anything or asks anything of the store, so one story always gives one
/// brief and one list of findings, and the golden tests can pin both down.
#[test]
fn the_brief_compiler_and_the_checks_read_nothing_but_the_story() {
    let pure = |name: &str| name == "compile.rs" || name.starts_with("check/");
    let sources = sources();
    let files: Vec<&(String, String)> = sources.iter().filter(|(name, _)| pure(name)).collect();
    assert!(files.len() >= 5, "compile.rs and the check folder were not found");
    for (name, source) in files {
        for line in code(source) {
            for reach in [
                "std::fs",
                "std::io",
                "std::env",
                "std::process",
                "std::time",
                "SystemTime",
                "Instant",
                "crate::store",
                "crate::tools",
                "rand::",
            ] {
                assert!(!line.contains(reach), "{name} reaches past the story: {line}");
            }
        }
    }
}

/// A program storypnt starts (an agent's program, a key command, the
/// editor) inherits the person's environment and is given nothing more:
/// so no key storypnt resolved for one vendor can reach another program.
/// (SAFE-019, convention 5.3)
///
/// The one exception is the fence `host.rs` puts round a test binary's
/// programs, in a debug build: PATH and the homes pointed into the test's
/// own folder, inside `fn fenced`, which a release build does not have.
#[test]
fn no_child_program_is_handed_anything_in_its_environment() {
    for (name, source) in sources() {
        let source = match name.as_str() {
            "host.rs" => fence_taken_out(&source),
            _ => source,
        };
        for line in code(&source) {
            for adding in [".env(", ".envs("] {
                assert!(
                    !line.contains(adding),
                    "src/{name} gives a child program something in its environment: {}",
                    line.trim()
                );
            }
        }
    }
}

/// `source` without the body of `fn fenced`, after checking that it is
/// built for debug alone, and that storypnt puts it on a program only
/// there: a release build holds none of the test sandbox.
fn fence_taken_out(source: &str) -> String {
    // A checkout on Windows may have CRLF line ends.
    let source = source.replace("\r\n", "\n");
    let source = source.as_str();
    let start = source.find("fn fenced(").expect("host.rs has its fence");
    assert!(
        source[..start].trim_end().ends_with("#[cfg(debug_assertions)]"),
        "the fence is in a release build"
    );
    for (at, _) in source.match_indices("fenced(&mut command, sandbox)") {
        let before = &source[..at];
        let gate = before.rfind("#[cfg(debug_assertions)]").expect("a gate on the fence");
        assert!(
            !before[gate..].contains("\n}\n") && !before[gate..].contains("fn "),
            "storypnt fences a program in a release build"
        );
    }
    let end = start + source[start..].find("\n}\n").expect("the fence ends");
    format!("{}{}", &source[..start], &source[end..])
}

/// Every program storypnt starts is made in `host.rs`, where a test's are
/// fenced off from the person's: no other module starts one, except
/// `os_folder.rs`, which runs only the system's own programs by their
/// full paths to learn where the person's folder is. (Family rule on
/// tests and host programs)
#[test]
fn no_program_is_started_but_through_host() {
    for (name, source) in sources() {
        if matches!(name.as_str(), "host.rs" | "os_folder.rs") {
            continue;
        }
        for line in code(&source) {
            assert!(
                !line.contains("Command::new("),
                "src/{name} starts a program outside host.rs: {}",
                line.trim()
            );
            // The fence is for test programs, which call it themselves.
            assert!(
                !line.contains("host::fence("),
                "src/{name} fences a program: {}",
                line.trim()
            );
        }
    }
}

/// No test starts a program but through `tests/common`, which fences it
/// from the person's programs, settings and keys: storypnt, this test
/// program again, and the real typst and tmux by their full paths. The
/// system's own programs go through `storypnt::host::system`, by theirs.
/// (Family rule on tests and host programs)
#[test]
fn no_test_starts_a_program_but_fenced() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut checked = 0;
    for entry in std::fs::read_dir(&folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|ending| ending != "rs") || path.ends_with("layers.rs") {
            continue;
        }
        checked += 1;
        let source = std::fs::read_to_string(&path).unwrap();
        for line in source.lines() {
            assert!(
                !line.contains("Command::new("),
                "{} starts a program outside tests/common: {}",
                path.display(),
                line.trim()
            );
        }
    }
    assert!(checked > 20, "the tests were not found");
}

/// What is known of each vendor lives with the code that speaks to it:
/// outside `provider/` and the settings that name a format (`config`),
/// no code picks out one vendor's format or names a vendor's host, so
/// adding a vendor touches its own module and nothing else. A module's
/// unit tests may name one. (MODEL-003)
#[test]
fn no_vendor_is_known_outside_provider() {
    let may_know = |name: &str| name.starts_with("provider/") || name.starts_with("config");
    let vendors = [
        "Wire::Anthropic",
        "Wire::OpenAi",
        "Wire::Gemini",
        "Wire::Compatible",
        "anthropic.com",
        "openai.com",
        "googleapis.com",
        "openrouter.ai",
        "msgbatch",
    ];
    let mut found = Vec::new();
    for (name, source) in sources().iter().filter(|(name, _)| !may_know(name)) {
        let before_tests = source.split("#[cfg(test)]").next().unwrap_or_default();
        for line in code(before_tests) {
            for vendor in vendors {
                if line.contains(vendor) {
                    found.push(format!("{name}: {}", line.trim()));
                }
            }
        }
    }
    assert!(found.is_empty(), "vendor code outside provider:\n{}", found.join("\n"));
}
