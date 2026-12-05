//! `storypnt config`, run as a person would run it, on a providers.ini of
//! the test's own. (CLI-003, SAFE-006)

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
        &["add", "opus", "--api", "anthropic", "--model", "claude-opus-5-5"],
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
    assert_eq!(shown, "[opus]\napi = anthropic\nmodel = claude-opus-5-5\n\n");

    let again = error(&config(
        home.path(),
        &["add", "opus", "--api", "openai", "--model", "x"],
    ));
    assert!(
        again.contains("opus is set up already: add --force to change it"),
        "{again}"
    );
    ok(&config(
        home.path(),
        &["add", "opus", "--price-in=3", "--price-out", "15", "--force"],
    ));
    let changed = std::fs::read_to_string(providers(home.path())).unwrap();
    assert!(
        changed.contains("model = claude-opus-5-5\nprice_in = 3\nprice_out = 15\n"),
        "{changed}"
    );

    assert_eq!(ok(&config(home.path(), &["remove", "opus"])), "removed opus\n");
    assert_eq!(
        ok(&config(home.path(), &["list"])),
        "no models yet: storypnt config add NAME\n"
    );
}

#[test]
fn a_key_is_refused_and_never_written() {
    let home = Folder::new();
    let pasted = error(&config(
        home.path(),
        &[
            "add",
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
        &["add", "local", "--api", "compatible", "--model", "llama3.3"],
    ));
    assert!(url.contains("[local] needs url"), "{url}");
    let api = error(&config(home.path(), &["add", "local", "--model", "llama3.3"]));
    assert!(api.contains("[local] needs api"), "{api}");
}

#[test]
fn check_asks_the_vendor_about_the_model_and_sends_no_story() {
    let standin = Standin::start(vec![Reply::Whole(
        200,
        r#"{"data":[{"id":"llama3.3","context_length":131072}]}"#.to_string(),
    )]);
    let home = Folder::new();
    let url = format!("{}/v1", standin.url);
    ok(&config(
        home.path(),
        &[
            "add",
            "local",
            "--api",
            "compatible",
            "--model",
            "llama3.3",
            "--url",
            &url,
        ],
    ));
    let checked = ok(&config(home.path(), &["check", "local"]));
    assert_eq!(
        checked,
        format!(
            "local: {} answers\n  reads up to 131,072 tokens\n  writes up to not said\n  costs free: it runs on this machine\n",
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
            "add",
            "far",
            "--api",
            "compatible",
            "--model",
            "llama3.3",
            "--url",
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
        &["add", "opus", "--api", "anthropic", "--model", "claude-opus-5-5"],
    ));
    let missing = error(&config(home.path(), &["check", "opus"]));
    assert!(
        missing.contains("no key: ANTHROPIC_API_KEY is not set in the environment"),
        "{missing}"
    );
}
