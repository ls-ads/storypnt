//! `storypnt config`, run as a person would run it, on a providers.ini of
//! the test's own. (CLI-017, SAFE-006)

mod common;
mod standin;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::Folder;
use standin::{Reply, Standin};

/// Run `storypnt config` with its config folder inside `home`.
fn config(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_storypnt"))
        .arg("config")
        .args(args)
        .env("APPDATA", home)
        .env("XDG_CONFIG_HOME", home)
        .env_remove("ANTHROPIC_API_KEY")
        .output()
        .expect("storypnt should start")
}

fn providers(home: &Path) -> PathBuf {
    home.join("storypnt").join("providers.ini")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

fn ok(output: &Output) -> String {
    assert!(output.status.success(), "failed: {}", text(&output.stderr));
    text(&output.stdout)
}

fn error(output: &Output) -> String {
    assert_eq!(output.status.code(), Some(1), "should fail: {}", text(&output.stdout));
    let error = text(&output.stderr);
    assert!(error.starts_with("storypnt: "), "{error}");
    error
}

#[test]
fn a_model_is_added_listed_shown_and_removed() {
    let home = Folder::new();
    let added = ok(&config(
        home.path(),
        &["set", "opus", "--api", "anthropic", "--model", "claude-opus-5-5"],
    ));
    assert!(
        added.starts_with("added opus: claude-opus-5-5 (Anthropic)\n"),
        "{added}"
    );
    let file = std::fs::read_to_string(providers(home.path())).unwrap();
    assert_eq!(file, "[opus]\napi = anthropic\nmodel = claude-opus-5-5\n");

    let listed = ok(&config(home.path(), &["list"]));
    assert_eq!(
        listed,
        "opus  claude-opus-5-5 (Anthropic)  $4 in, $20 out a million tokens, at list prices of 2026-12-04, an estimate\n"
    );
    let shown = ok(&config(home.path(), &["show", "opus"]));
    assert_eq!(
        shown,
        "[opus]\napi = anthropic\nmodel = claude-opus-5-5\n\n; api: Anthropic's Messages API\n"
    );

    let again = error(&config(
        home.path(),
        &["set", "opus", "--api", "openai", "--model", "x"],
    ));
    assert!(
        again.contains("opus is set up already: add --force to change it"),
        "{again}"
    );
    ok(&config(
        home.path(),
        &["set", "opus", "--price-in=3", "--price-out", "15", "--force"],
    ));
    let changed = std::fs::read_to_string(providers(home.path())).unwrap();
    assert!(
        changed.contains("model = claude-opus-5-5\nprice_in = 3\nprice_out = 15\n"),
        "{changed}"
    );

    // Removing cannot be undone: it asks, and with nobody to ask it waits
    // for --yes. (CLI-017)
    assert!(error(&config(home.path(), &["remove", "opus"])).contains("add --yes"));
    assert_eq!(ok(&config(home.path(), &["remove", "opus", "--yes"])), "removed opus\n");
    assert_eq!(
        ok(&config(home.path(), &["list"])),
        "no models yet: storypnt config set NAME\n"
    );
}

#[test]
fn a_key_is_refused_and_never_written() {
    let home = Folder::new();
    let pasted = error(&config(
        home.path(),
        &[
            "set",
            "opus",
            "--api",
            "anthropic",
            "--model",
            "m",
            "--key-env",
            "sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123",
        ],
    ));
    assert!(pasted.contains("looks like a key itself"), "{pasted}");
    assert!(!providers(home.path()).exists(), "nothing was written");
    std::fs::create_dir_all(home.path().join("storypnt")).unwrap();
    std::fs::write(
        providers(home.path()),
        "[opus]\napi = anthropic\nmodel = m\napi_key = abc\n",
    )
    .unwrap();
    let kept = error(&config(home.path(), &["check"]));
    assert!(kept.contains("must not keep a key in providers.ini"), "{kept}");
}

#[test]
fn what_a_model_needs_and_was_not_given_is_said_when_nobody_can_be_asked() {
    let home = Folder::new();
    let url = error(&config(
        home.path(),
        &["set", "local", "--api", "compatible", "--model", "llama3.3"],
    ));
    assert!(url.contains("[local] needs url"), "{url}");
    let api = error(&config(home.path(), &["set", "local", "--model", "llama3.3"]));
    assert!(api.contains("[local] needs api"), "{api}");
}

#[test]
fn check_asks_the_vendor_about_the_model_and_sends_no_story() {
    let standin = Standin::start(vec![Reply::Whole(
        200,
        r#"{"data":[{"id":"llama3.3","context_length":131072,"supported_parameters":["tools"]}]}"#.to_string(),
    )]);
    let home = Folder::new();
    let url = format!("{}/v1", standin.url);
    ok(&config(
        home.path(),
        &[
            "set",
            "local",
            "--api",
            "compatible",
            "--model",
            "llama3.3",
            "--endpoint",
            &url,
        ],
    ));
    let checked = ok(&config(home.path(), &["check", "local"]));
    assert_eq!(
        checked,
        format!(
            "local: {} answers\n  reads up to 131,072 tokens\n  writes up to not said\n  can use tools, as its vendor says, so a talk with it works\n  costs free: it runs on this machine\n",
            "llama.cpp"
        )
        .replace("llama.cpp", &vendor_for(&standin.url))
    );
    let seen = standin.requests();
    assert_eq!((seen[0].method.as_str(), seen[0].path.as_str()), ("GET", "/v1/models"));
    assert!(seen[0].body.is_empty());
}

/// A model is reached through the proxy the usual variables name. This one
/// is at a host no name server knows, so only the proxy can reach it: the
/// stand-in, which opens the tunnel and answers what comes through it.
/// (DIST-005)
#[test]
fn a_model_is_reached_through_the_proxy_the_environment_names() {
    let proxy = Standin::start(vec![Reply::Whole(
        200,
        r#"{"data":[{"id":"llama3.3","context_length":131072}]}"#.to_string(),
    )]);
    let home = Folder::new();
    ok(&config(
        home.path(),
        &[
            "set",
            "far",
            "--api",
            "compatible",
            "--model",
            "llama3.3",
            "--endpoint",
            "http://model.invalid/v1",
        ],
    ));
    let mut command = Command::new(env!("CARGO_BIN_EXE_storypnt"));
    command
        .args(["config", "check", "far"])
        .env("APPDATA", home.path())
        .env("XDG_CONFIG_HOME", home.path());
    // Only this proxy, whatever the machine running the test has set.
    for name in [
        "ALL_PROXY",
        "all_proxy",
        "HTTPS_PROXY",
        "https_proxy",
        "NO_PROXY",
        "no_proxy",
    ] {
        command.env_remove(name);
    }
    let checked = ok(&command
        .env("HTTP_PROXY", &proxy.url)
        .output()
        .expect("storypnt should start"));
    assert!(checked.starts_with("far: model.invalid answers"), "{checked}");
    let seen = proxy.requests();
    assert_eq!(
        (seen[0].method.as_str(), seen[0].path.as_str()),
        ("CONNECT", "model.invalid:80")
    );
    assert_eq!((seen[1].method.as_str(), seen[1].path.as_str()), ("GET", "/v1/models"));
}

/// What storypnt calls a server at this address: its host and port, as
/// it knows no vendor there.
fn vendor_for(url: &str) -> String {
    url.trim_start_matches("http://").to_string()
}

#[test]
fn a_model_without_a_key_is_said_by_name() {
    let home = Folder::new();
    ok(&config(
        home.path(),
        &["set", "opus", "--api", "anthropic", "--model", "claude-opus-5-5"],
    ));
    let missing = error(&config(home.path(), &["check", "opus"]));
    assert!(
        missing.contains("no key: ANTHROPIC_API_KEY is not set in the environment"),
        "{missing}"
    );
    // And the way that works without one. (MODEL-002)
    assert!(
        missing.contains("a Claude subscription can draft through Claude Code instead"),
        "{missing}"
    );
}

/// Write `text` as the author's providers.ini.
fn written(home: &Path, text: &str) {
    std::fs::create_dir_all(home.join("storypnt")).unwrap();
    std::fs::write(providers(home), text).unwrap();
}

/// A note after a heading, as after a value: each model keeps its own
/// settings, and the one above is not made into the one below.
#[test]
fn a_comment_after_a_heading_leaves_each_model_its_own() {
    let home = Folder::new();
    written(
        home.path(),
        "[opus]\napi = anthropic\nmodel = claude-opus-5-5\n\n[haiku] ; the cheap one, for checks\napi = anthropic\nmodel = claude-haiku-5-5\n",
    );
    let listed = ok(&config(home.path(), &["list"]));
    assert!(listed.starts_with("opus  claude-opus-5-5 (Anthropic)"), "{listed}");
    assert!(listed.contains("haiku  claude-haiku-5-5 (Anthropic)"), "{listed}");
}

/// A key pasted where its variable's name goes is refused whoever sold it:
/// Mistral's are 32 letters and digits with no prefix. (SAFE-006)
#[test]
fn a_mistral_key_given_as_its_variable_is_refused_and_never_written() {
    let home = Folder::new();
    let key = "Xk3j9Qm2Lp8Rt5Vw1Yz4Bn7Cd0Fg6HsA"; // made up, in the shape of one
    let output = config(
        home.path(),
        &[
            "set",
            "mistral",
            "--api",
            "compatible",
            "--endpoint",
            "https://api.mistral.ai/v1",
            "--model",
            "mistral-large-4",
            "--key-env",
            key,
        ],
    );
    let file = std::fs::read_to_string(providers(home.path())).unwrap_or_default();
    assert!(!file.contains(key), "the key was written to providers.ini:\n{file}");
    assert!(error(&output).contains("looks like a key itself"));
}

/// A model's id is not a key, however long: an OpenAI fine-tune's, or a
/// model Ollama took from Hugging Face.
#[test]
fn a_long_model_id_is_not_taken_for_a_key() {
    let home = Folder::new();
    ok(&config(
        home.path(),
        &[
            "set",
            "tuned",
            "--api",
            "openai",
            "--model",
            "ft:gpt-6.1-terra-2026-11-02:acme:noir:B7xQ2mLk",
        ],
    ));
    ok(&config(
        home.path(),
        &[
            "set",
            "local",
            "--api",
            "compatible",
            "--endpoint",
            "http://localhost:11434/v1",
            "--model",
            "hf.co/bartowski/Llama-3.3-70B-Instruct-GGUF:Q4_K_M",
        ],
    ));
}

/// A key command goes to the shell as written, its quotes the shell's: on
/// Windows they are not escaped again on the way to cmd, so a path with a
/// space in it, quoted, is read as one path.
#[test]
fn a_key_command_with_quotes_gives_the_key_it_prints() {
    let folder = Folder::new();
    let keys = folder.path().join("my keys");
    std::fs::create_dir_all(&keys).unwrap();
    let file = keys.join("key.txt");
    std::fs::write(&file, "sk-quoted\n").unwrap();
    let reader = if cfg!(windows) { "type" } else { "cat" };
    let command = format!("{reader} \"{}\"", file.display());
    let source = storypnt::provider::KeySource::Command(command);
    let key = source.borrow().unwrap().unwrap();
    assert_eq!(key.reveal(), "sk-quoted");
}

/// Ollama lists a model with its tag, `llama3.3:latest`, and answers to
/// the name without it, as providers.ini's own example names it.
#[test]
fn check_finds_an_ollama_model_named_without_its_tag() {
    let standin = Standin::start(vec![Reply::Whole(
        200,
        r#"{"object":"list","data":[{"id":"llama3.3:latest","object":"model","owned_by":"library"}]}"#.to_string(),
    )]);
    let home = Folder::new();
    let url = format!("{}/v1", standin.url);
    ok(&config(
        home.path(),
        &[
            "set",
            "local",
            "--api",
            "compatible",
            "--model",
            "llama3.3",
            "--endpoint",
            &url,
        ],
    ));
    let checked = ok(&config(home.path(), &["check", "local"]));
    assert!(checked.starts_with("local: "), "{checked}");
}

/// Windows PowerShell 5.1 saves UTF-8 with a byte-order mark: the first
/// model is still read.
#[test]
fn a_file_saved_with_a_byte_order_mark_keeps_its_first_model() {
    let home = Folder::new();
    written(
        home.path(),
        "\u{feff}[opus]\napi = anthropic\nmodel = claude-opus-5-5\n",
    );
    let listed = ok(&config(home.path(), &["list"]));
    assert!(listed.starts_with("opus  claude-opus-5-5"), "{listed}");
}

/// Removing a model keeps everything else, comments too: the one over the
/// next model belongs to that model.
#[test]
fn removing_a_model_keeps_the_comment_over_the_next() {
    let home = Folder::new();
    written(
        home.path(),
        "[opus]\napi = anthropic\nmodel = claude-opus-5-5\n\n; on this machine, for rough drafts\n[local]\napi = compatible\nmodel = llama3.3\nurl = http://localhost:11434/v1\n",
    );
    ok(&config(home.path(), &["remove", "opus", "--yes"]));
    let file = std::fs::read_to_string(providers(home.path())).unwrap();
    assert!(file.contains("; on this machine, for rough drafts"), "{file}");
}

/// A model's id in any script is looked up in the price table without a
/// crash.
#[test]
fn a_model_id_in_any_script_is_priced_without_a_crash() {
    let home = Folder::new();
    let added = config(
        home.path(),
        &[
            "set",
            "qwen",
            "--api",
            "compatible",
            "--endpoint",
            "https://dashscope.example/v1",
            "--model",
            "qwen4-max-日本語",
        ],
    );
    assert!(
        added.status.code().is_some_and(|code| code <= 1),
        "{}",
        text(&added.stderr)
    );
}

/// `config edit` runs the editor as `e` in the terminal view does: the line
/// in `VISUAL` goes to the shell whole, so a quoted path with a space in it
/// stays one path, and a command the shell knows is found.
#[test]
fn config_edit_runs_the_editor_line_through_the_shell() {
    let home = Folder::new();
    let folder = home.path().join("my models");
    std::fs::create_dir_all(&folder).unwrap();
    let model = folder.join("model.ini");
    std::fs::write(
        &model,
        "[pico]\napi = compatible\nmodel = qwen3\nurl = http://localhost:11434/v1\n",
    )
    .unwrap();
    // An "editor" that adds the model to the file it is given.
    let reader = if cfg!(windows) { "type" } else { "cat" };
    let editor = format!("{reader} \"{}\" >>", model.display());
    let output = Command::new(env!("CARGO_BIN_EXE_storypnt"))
        .args(["config", "edit"])
        .env("APPDATA", home.path())
        .env("XDG_CONFIG_HOME", home.path())
        .env("VISUAL", &editor)
        .output()
        .expect("storypnt should start");
    assert_eq!(ok(&output), "providers.ini is fine: 1 model\n");
    let file = std::fs::read_to_string(providers(home.path())).unwrap();
    assert!(file.contains("[pico]"), "{file}");
}

/// `config edit` works on a copy: one that does not check out leaves
/// providers.ini as it was, and the next edit opens the copy again.
/// (CLI-017)
#[test]
fn a_broken_edit_leaves_providers_ini_as_it_was() {
    let home = Folder::new();
    ok(&config(
        home.path(),
        &[
            "set",
            "pico",
            "--api",
            "compatible",
            "--model",
            "qwen3",
            "--endpoint",
            "http://localhost:11434/v1",
        ],
    ));
    let before = std::fs::read_to_string(providers(home.path())).unwrap();
    let broken = home.path().join("broken.ini");
    std::fs::write(&broken, "[pico]\napi = nonsense\n").unwrap();
    let reader = if cfg!(windows) { "type" } else { "cat" };
    let editor = format!("{reader} \"{}\" >>", broken.display());
    let output = Command::new(env!("CARGO_BIN_EXE_storypnt"))
        .args(["config", "edit"])
        .env("APPDATA", home.path())
        .env("XDG_CONFIG_HOME", home.path())
        .env("VISUAL", &editor)
        .output()
        .expect("storypnt should start");
    assert!(error(&output).contains("left as it was"));
    assert_eq!(std::fs::read_to_string(providers(home.path())).unwrap(), before);
    assert!(providers(home.path()).with_file_name("providers.ini.edit").exists());
}

/// One word for registering a model across the family: `config add` is
/// refused, naming `config set`. (CLI-017)
#[test]
fn config_add_is_refused_naming_config_set() {
    let home = Folder::new();
    let output = config(home.path(), &["add", "opus", "--api", "anthropic", "--model", "m"]);
    // An old name is a usage error, as on every command. (CLI-007)
    assert_eq!(output.status.code(), Some(2));
    let refused = text(&output.stderr);
    assert!(refused.contains("is now `config set`"), "{refused}");
    assert!(!providers(home.path()).exists());
}

/// The short spellings `ls` and `rm` are refused too, each naming the
/// word every datapnt tool uses. (CLI-017)
#[test]
fn config_ls_and_rm_are_refused_naming_list_and_remove() {
    let home = Folder::new();
    for (old, new) in [("ls", "`config list`"), ("rm", "`config remove`")] {
        let mut args = vec![old];
        if old == "rm" {
            args.push("opus");
        }
        let output = config(home.path(), &args);
        assert_eq!(output.status.code(), Some(2), "{old}");
        let refused = text(&output.stderr);
        assert!(refused.contains(&format!("is now {new}")), "{refused}");
    }
}

/// `STORYPNT_HOME` holds storypnt's own files on every system, in place
/// of the usual config folder; it moves no trust. (CLI-018)
#[test]
fn storypnt_home_moves_providers_ini() {
    let usual = Folder::new();
    let moved = Folder::new();
    let output = Command::new(env!("CARGO_BIN_EXE_storypnt"))
        .args([
            "config",
            "set",
            "opus",
            "--api",
            "anthropic",
            "--model",
            "claude-opus-5-5",
        ])
        .env("APPDATA", usual.path())
        .env("XDG_CONFIG_HOME", usual.path())
        .env("STORYPNT_HOME", moved.path())
        .output()
        .expect("storypnt should start");
    ok(&output);
    assert!(moved.path().join("providers.ini").exists());
    assert!(!providers(usual.path()).exists());
}

/// The key's variable may come from a named env file; the file is kept
/// by its whole path, and none of its values is written or printed.
/// (SAFE-018)
#[test]
fn a_key_env_can_name_the_env_file_it_is_read_from() {
    let home = Folder::new();
    let file = home.path().join("keys.env");
    std::fs::write(&file, "ANTHROPIC_API_KEY=sk-ant-in-the-file\n").unwrap();
    let added = config(
        home.path(),
        &[
            "set",
            "opus",
            "--api",
            "anthropic",
            "--model",
            "claude-opus-5-5",
            "--key-env",
            "ANTHROPIC_API_KEY",
            "--env-file",
            file.to_str().unwrap(),
        ],
    );
    let said = ok(&added);
    assert!(!said.contains("sk-ant-in-the-file"), "{said}");
    let written = std::fs::read_to_string(providers(home.path())).unwrap();
    assert!(written.contains("env_file = "), "{written}");
    assert!(!written.contains("sk-ant-in-the-file"), "{written}");
    let shown = ok(&config(home.path(), &["show", "opus"]));
    assert!(!shown.contains("sk-ant-in-the-file"), "{shown}");

    let refused = config(
        home.path(),
        &[
            "set",
            "other",
            "--api",
            "anthropic",
            "--model",
            "m",
            "--key-command",
            "echo x",
            "--env-file",
            "x.env",
        ],
    );
    assert!(!refused.status.success());
}

/// Words config cannot use are a usage error, exit 2; a set-up it cannot
/// use is a failure, exit 1. A question goes to standard error, so that
/// standard output holds only the answer. (CLI-007)
#[test]
fn config_misuse_exits_2_and_asks_on_stderr() {
    let home = Folder::new();
    for words in [
        &["set", "opus", "--colour", "blue"][..],
        &["set", "opus", "--model"],
        &["frobnicate"],
        &["add", "opus"],
    ] {
        let output = config(home.path(), words);
        assert_eq!(output.status.code(), Some(2), "{words:?}: {}", text(&output.stderr));
        assert!(text(&output.stderr).starts_with("storypnt: "), "{words:?}");
        assert!(!text(&output.stderr).contains("usage: "), "{words:?}");
    }
    let failed = config(home.path(), &["show", "nobody"]);
    assert_eq!(failed.status.code(), Some(1), "{}", text(&failed.stderr));
}

/// With --json, config answers as one object: the models as items, one
/// model's settings as fields, and what any other command says as lines.
/// (CLI-008)
#[test]
fn config_answers_as_json() {
    let home = Folder::new();
    ok(&config(
        home.path(),
        &[
            "set",
            "opus",
            "--api",
            "anthropic",
            "--model",
            "claude-opus-5-5",
            "--default",
            "yes",
        ],
    ));
    let listed: serde_json::Value = serde_json::from_slice(&config(home.path(), &["list", "--json"]).stdout).unwrap();
    assert_eq!(listed["items"][0]["name"], "opus");
    assert_eq!(listed["items"][0]["default"], true);
    let shown: serde_json::Value =
        serde_json::from_slice(&config(home.path(), &["--json", "show", "opus"]).stdout).unwrap();
    assert_eq!(shown["settings"]["model"], "claude-opus-5-5");

    // `compatible` is said to be the Chat Completions format at the
    // endpoint named, not OpenAI's own API.
    ok(&config(
        home.path(),
        &[
            "set",
            "local",
            "--api",
            "compatible",
            "--model",
            "qwen3",
            "--endpoint",
            "http://localhost:11434/v1",
        ],
    ));
    let local = ok(&config(home.path(), &["show", "local"]));
    assert!(local.contains("; api: the Chat Completions format"), "{local}");
    let local: serde_json::Value =
        serde_json::from_slice(&config(home.path(), &["--json", "show", "local"]).stdout).unwrap();
    assert!(
        local["api_means"].as_str().unwrap().contains("at the endpoint named"),
        "{local}"
    );
    let checked: serde_json::Value = serde_json::from_slice(&config(home.path(), &["check", "--json"]).stdout).unwrap();
    assert!(
        checked["said"][0]
            .as_str()
            .unwrap()
            .starts_with("providers.ini is fine")
    );
    let misused = config(home.path(), &["--json", "frobnicate"]);
    assert_eq!(misused.status.code(), Some(2));
}
