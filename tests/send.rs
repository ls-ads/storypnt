//! `storypnt send` hands a request to a running view through a folder of
//! the view's own, and gives back what the view said of it. (EDIT-008)

mod common;

use std::thread;
use std::time::Duration;

use common::Folder;
use storypnt::send::{self, Asked, Inbox};

/// Answer every request that comes to `inbox` with `answer` until `done`.
fn serve(mut inbox: Inbox, answer: &'static str, done: std::sync::mpsc::Receiver<()>) {
    while done.try_recv().is_err() {
        for request in inbox.take() {
            request.answer(&format!("{answer} {}", request.asked.target()));
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_request_reaches_the_view_and_its_answer_comes_back() {
    let folder = Folder::new();
    let run = folder.file("run");
    std::fs::write(folder.file("tides.storypnt"), "").unwrap();
    let inbox = Inbox::open(&run, &folder.file("tides.storypnt")).unwrap();
    let (stop, done) = std::sync::mpsc::channel();
    let view = thread::spawn(move || serve(inbox, "showing", done));

    let said = send::send_in(&run, &Asked::Show("The Salt Stair".to_string()), None);
    assert_eq!(said.as_deref(), Ok("showing The Salt Stair"));
    // Named by its story, or by its process.
    let said = send::send_in(&run, &Asked::Show("x".to_string()), Some("tides.storypnt"));
    assert!(said.is_ok(), "{said:?}");
    let pid = format!("pid:{}", std::process::id());
    assert!(send::send_in(&run, &Asked::Show("x".to_string()), Some(&pid)).is_ok());
    let other = send::send_in(&run, &Asked::Show("x".to_string()), Some("other.storypnt"));
    assert_eq!(other, Err("no running storypnt shows other.storypnt".to_string()));

    stop.send(()).unwrap();
    view.join().unwrap();
    // The view gone, its folder is too, and nothing is found.
    let none = send::send_in(&run, &Asked::Show("x".to_string()), None).unwrap_err();
    assert!(none.starts_with("no running storypnt was found"), "{none}");
}

#[test]
fn a_refusal_comes_back_as_an_error() {
    let folder = Folder::new();
    let run = folder.file("run");
    let mut inbox = Inbox::open(&run, &folder.file("tides.storypnt")).unwrap();
    let sender = {
        let run = run.clone();
        thread::spawn(move || send::send_in(&run, &Asked::Draft("s1".to_string()), None))
    };
    while !sender.is_finished() {
        for request in inbox.take() {
            request.answer("refused: a run is at work");
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(sender.join().unwrap(), Err("a run is at work".to_string()));
}
