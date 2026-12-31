//! The requests and answers as they are written, and the page's types.

mod typescript;

use super::*;
use serde_json::json;

#[test]
fn a_profile_with_book_choices_fits_the_command_depth_limit() {
    let mut profile = json!({
        "engine": "Strong", "color": "White", "elo": 1500, "vintage": "mm4",
        "level": 1, "module": "auto", "clock": "5+3", "voicePack": "",
        "bookFile": "a.bin", "tutor": "off"
    });
    let decode = |values: &serde_json::Value| {
        let json = json!({
            "game": {"id": 2, "ply": 0, "fen": "start"},
            "command": {"saveProfile": {"name": "A", "revision": 1, "replaces": null, "profile": values}}
        });
        read::<CommandRequest>(json.to_string().as_bytes())
    };
    let Command::SaveProfile { profile: old, .. } = decode(&profile).expect("old profile").command
    else {
        panic!("a save command")
    };
    assert_eq!(old.book_play, BookOptions::default());
    profile["bookSelection"] = json!("highest");
    profile["bookMinimum"] = json!(20);
    profile["bookMoves"] = json!(6);
    let Command::SaveProfile { profile: new, .. } = decode(&profile).expect("book profile").command
    else {
        panic!("a save command")
    };
    assert_eq!(new.book_play.book_minimum.percent(), 20);
    for options in [old.book_play, new.book_play] {
        let play = femtochess_core::books::BookPlay::from(options);
        assert_eq!(BookOptions::from(play), options);
    }
    assert_eq!(
        new.book_play.book_moves.map(std::num::NonZeroU8::get),
        Some(6)
    );
    profile["bookMinimum"] = json!(101);
    assert_eq!(decode(&profile), Err(WebError::NotUnderstood));
}

#[test]
fn a_panel_key_fits_the_command_depth_limit() {
    let request=read::<CommandRequest>(br#"{"game":{"id":2,"ply":0,"fen":"start"},"command":{"panel":{"ticket":3,"input":{"down":1}}}}"#).expect("a single key");
    assert!(matches!(
        request.command,
        Command::Panel {
            ticket: 3,
            input: PanelInput::Down(1)
        }
    ));
}

#[test]
fn a_request_goes_no_deeper_than_its_types() {
    for shallow in [
        r#""undo""#,
        r#" {"a":{"b":{"c":{}}},"c":[1,[[2]]]}"#,
        r#"{"file":"Najdorf [[[[B90]]]].pgn"}"#,
        r#"{"name":"{[[[{}]]]} and \"[[[[\" and \\"}"#,
    ] {
        assert!(is_shallow(shallow.as_bytes()), "{shallow}");
    }
    let deep = "[".repeat(100_000);
    for refused in [
        r#"{"a":{"b":{"c":{"d":{}}}}}"#,
        r#"{"a":"\\","b":[[[[1]]]]}"#,
        &deep,
        &format!(r#"{{"a":{deep}"#),
    ] {
        let start = refused.get(..20).unwrap_or(refused);
        assert!(!is_shallow(refused.as_bytes()), "{start}");
    }
}

#[test]
fn a_command_needs_the_game_it_is_for() {
    let game = json!({"id": 7, "ply": 2, "fen": "a FEN"});
    let read = |json: &serde_json::Value| read::<CommandRequest>(json.to_string().as_bytes());
    let whole = json!({"game": game, "command": "undo"});
    assert_eq!(
        read(&whole),
        Ok(CommandRequest {
            game: Anchor {
                id: 7,
                ply: 2,
                fen: "a FEN".into()
            },
            command: Command::Undo,
        })
    );
    for refused in [
        json!({"command": "undo"}),
        json!({"game": game, "command": "nothing"}),
        json!({"game": game, "command": {}}),
        json!({"game": {"id": -7, "ply": 2, "fen": ""}, "command": "undo"}),
        // Without the player's consent, and with half of it.
        json!({"game": game, "command": "practice"}),
        json!({"game": game, "command": {"practice": {"confirmed": true}}}),
    ] {
        assert_eq!(read(&refused), Err(WebError::NotUnderstood), "{refused}");
    }
}

#[test]
fn a_question_is_read_by_its_name() {
    assert_eq!(read(br#""progress""#), Ok(Question::Progress));
    assert_eq!(
        read(br#"{"programs":{"offset":32}}"#),
        Ok(Question::Programs { offset: 32 })
    );
    for refused in [
        "",
        "[]",
        r#"{"op":"progress"}"#,
        r#""programs""#,
        r#"{"programs":{}}"#,
        r#"{"programs":{"offset":"32"}}"#,
        r#"{"programs":{"offset":1.5}}"#,
        r#"{"programs":{"offset":0},"progress":null}"#,
        r#""undo""#,
        r#""progress"#,
    ] {
        let read = read::<Question>(refused.as_bytes());
        assert_eq!(read, Err(WebError::NotUnderstood), "{refused}");
    }
}

#[test]
fn an_address_names_a_file_in_any_language() {
    assert_eq!(read_query("offset=64"), Ok(Page { offset: 64 }));
    assert_eq!(
        read_query("folder=repertoires&name=%C3%89cossaise+%5BC45%5D.pgn"),
        Ok(Read {
            folder: Folder::Repertoires,
            name: "Écossaise [C45].pgn".into()
        })
    );
    assert_eq!(
        read_query("as=replacement&name=a.pgn&original=abc"),
        Ok(Upload::Replacement {
            name: "a.pgn".into(),
            original: "abc".into()
        })
    );
    for refused in ["", "offset=", "offset=-1", "offset=99999999999999999999"] {
        let read = read_query::<Page>(refused);
        assert_eq!(read, Err(WebError::NotUnderstood), "{refused}");
    }
    for refused in ["name=a.pgn", "folder=config&name=a.pgn", "folder=games"] {
        let read = read_query::<Read>(refused);
        assert_eq!(read, Err(WebError::NotUnderstood), "{refused}");
    }
}

#[test]
fn an_answer_is_under_the_name_of_what_was_asked() {
    let answer = |reply: Reply| serde_json::to_value(reply).expect("an answer should be JSON");
    assert_eq!(answer(Reply::Done), json!(null));
    assert_eq!(
        answer(Answer::IsLegal(true).into()),
        json!({"isLegal": true})
    );
    assert_eq!(
        answer(Answer::ReviewStatus(None).into()),
        json!({"reviewStatus": null})
    );
}
