use super::*;
use femtochess_engines::panel::Failure;
use std::sync::mpsc;

fn pending(page: Page) -> (Open, mpsc::Sender<Response>) {
    let (send, receive) = mpsc::channel();
    let open = Open {
        game: 1,
        screen: Screen::Starting,
        page,
        offset: 0,
        held: None,
        waiting: Some(receive),
        queue: VecDeque::new(),
        refresh: STEP,
    };
    (open, send)
}

fn ready(page: Page) -> Open {
    let (mut open, send) = pending(page);
    open.receive();
    assert_eq!(open.local(PanelAction::Down(0)), None);
    send.send(Ok(Frame {
        display: Display::Digits([0; 4]),
        keys: &[
            "key-level",
            "key-a",
            "key-b",
            "key-c",
            "key-d",
            "key-e",
            "key-f",
        ],
        levels: 8,
    }))
    .expect("the panel is listening");
    open.receive();
    open
}

#[test]
fn failed_or_disconnected_workers_leave_the_keys_inactive() {
    for reply in [None, Some(Err(Failure::Halted))] {
        let (mut open, send) = pending(Page::Keys);
        if let Some(response) = reply {
            send.send(response).expect("the panel is listening");
        }
        drop(send);
        open.receive();
        assert_eq!(open.local(PanelAction::Down(0)), None);
    }
}

#[test]
fn pages_wrap_and_reset_needs_confirmation() {
    use PanelAction::{Down, More, Reset};
    let mut keys = ready(Page::Keys);
    assert_eq!(keys.local(More), None);
    assert_eq!(keys.local(Down(0)), Some(PanelInput::Down(6)));
    assert_eq!(keys.local(More), None);
    assert_eq!(keys.local(Down(0)), Some(PanelInput::Down(0)));
    assert_eq!(keys.local(Reset), None);
    assert_eq!(keys.local(Down(0)), None);
    assert_eq!(keys.local(More), None);
    assert_eq!(keys.local(Reset), None);
    assert_eq!(keys.local(Reset), Some(PanelInput::Reset));
    let mut levels = ready(Page::Levels);
    assert_eq!(levels.local(More), None);
    assert_eq!(levels.local(Down(1)), Some(PanelInput::Level(8)));
}

#[test]
fn only_the_owner_can_release_a_key_even_when_the_queue_fills() {
    use PanelInput::{Down, Level, Reset, Up};
    use Source::{Browser, Local};
    let mut panel = Controller {
        ticket: 1,
        open: Some(ready(Page::Keys)),
    };
    let mut press = |source, key| panel.input(source, key, STEP);
    assert!(matches!(press(Local, Down(7)), Err(WebError::BoardBusy)));
    assert!(press(Browser, Reset).is_ok());
    assert!(press(Local, Down(0)).is_ok());
    assert!(matches!(press(Browser, Up), Err(WebError::BoardBusy)));
    assert!(press(Local, Up).is_ok());
    assert!(matches!(press(Local, Level(1)), Err(WebError::BoardBusy)));
}

#[test]
fn selecting_a_level_returns_to_the_keypad() {
    let mut panel = Controller {
        ticket: 1,
        open: Some(ready(Page::Levels)),
    };
    let mut select = |key| panel.input(Source::Local, key, STEP);
    assert!(matches!(
        select(PanelInput::Level(9)),
        Err(WebError::BoardBusy)
    ));
    assert!(select(PanelInput::Level(8)).is_ok());
    assert!(select(PanelInput::Down(1)).is_ok());
}
