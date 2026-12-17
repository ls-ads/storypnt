//! Same manuscript and selection as terminal/smoke.mjs, with the real desktop store.
mod common;
use common::Folder;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{Event, KeyCode};
use storypnt::tools::{AUTHOR, Story};
use storypnt::tui::{App, theme::Theme};

#[test]
fn desktop_draft_matches_wasm_fixture() {
    let folder = Folder::new();
    let mut story = Story::create(&folder.file("Voyage.storypnt")).unwrap();
    let first = story.add_event_near(None, true, "Harbor").unwrap();
    let second = story.add_event_near(Some(&first), true, "Coast").unwrap();
    story.save_prose(&first, "One ship.", AUTHOR, "").unwrap();
    story.save_prose(&second, "Two boats.", AUTHOR, "").unwrap();
    let mut app = App::new(story, "Voyage".into(), Theme::catppuccin_mocha()).unwrap();
    for key in "3gt3G".chars() {
        app.on_input(&[Event::Key(KeyCode::Char(key).into())]);
    }
    let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
    term.draw(|frame| app.draw(frame)).unwrap();
    let screen = term.backend().buffer();
    let rows: Vec<String> = (1..23)
        .map(|y| (0..80).map(|x| screen[(x, y)].symbol()).collect())
        .collect();
    assert_eq!(rows, include_str!("../terminal/draft.txt").lines().collect::<Vec<_>>());
}
