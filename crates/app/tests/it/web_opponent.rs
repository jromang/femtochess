use crate::support::{Card, Setup};
use femtochess_web::Job;
use femtochess_web::api::{Anchor, Command, OpponentMove, Reply, WebError};

fn play(game: &Anchor, notation: &str) -> Job {
    Job::Opponent {
        game: game.id,
        played: Some(OpponentMove {
            game: game.clone(),
            notation: notation.into(),
        }),
    }
}

#[test]
fn the_invitation_is_limited_to_one_colour_and_one_game() {
    let card = Card::new("web-invitation");
    let mut device = Setup::on(&card).play();
    let before = device.anchor();
    let invite = Command::Invite { white: false };
    assert!(matches!(device.order(invite.clone()), Ok(Reply::State(_))));
    assert_eq!(device.web(play(&before, "e4")), Err(WebError::AccessEnded));
    let white = device.anchor();
    assert_eq!(device.web(play(&white, "e4")), Err(WebError::NotNow));
    assert_eq!(device.order(Command::UseKeyboard), Err(WebError::NotNow));
    assert!(device.state().keyboard.is_none());
    device.play("e2e4");
    device.tick();
    let black = device.anchor();
    assert_eq!(device.web(play(&white, "e5")), Err(WebError::StaleGame));
    assert_eq!(device.web(play(&black, "e4")), Err(WebError::IllegalMove));
    let Ok(Reply::State(reply)) = device.web(play(&black, "e5")) else {
        panic!("Black has the move");
    };
    assert!(reply.guest && reply.player.is_none() && reply.lines.is_none());
    assert_eq!(device.web(play(&black, "e5")), Err(WebError::NotNow));
    device.play_engines_move();
    device.tick();
    assert_eq!(device.plies(), 2);
    assert_eq!(device.order(Command::EndInvitation), Ok(Reply::Done));
    assert_eq!(device.web(play(&black, "e5")), Err(WebError::AccessEnded));
    assert!(!card.game().contains("BlackType \"program\""));
}

#[test]
fn an_invitation_cannot_replace_a_game_or_start_without_a_board() {
    let card = Card::new("web-invitation-offline");
    let mut device = Setup::without_board(&card).start();
    device.tick();
    let invite = Command::Invite { white: true };
    assert_eq!(
        device.order(invite.clone()),
        Err(WebError::BoardDisconnected)
    );
    let mut live = Setup::on(&card).play();
    live.play("d2d4");
    live.tick();
    assert_eq!(live.order(invite), Err(WebError::GameInProgress));
}
