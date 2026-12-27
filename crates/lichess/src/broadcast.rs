//! A single game in an unlisted broadcast. The round belongs to the account that created it.
use crate::{
    HOST,
    client::{Body, Call, Client},
    form,
    service::Failure,
    share::{RequestId, authorised, checked_id},
};
use serde::Deserialize;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Round {
    id: String,
    account: String,
    url: String,
}

impl Round {
    pub fn url(&self) -> &str {
        &self.url
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operation {
    Create {
        tournament: String,
        round: String,
        delay_seconds: u16,
    },
    Publish {
        round: Round,
        pgn: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Submission {
    pub id: RequestId,
    pub account: String,
    pub operation: Operation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub id: RequestId,
    pub result: Result<Round, Failure>,
}

#[derive(Deserialize)]
struct Identity {
    id: String,
}

#[derive(Deserialize)]
struct Created {
    tour: Identity,
}

#[derive(Deserialize)]
struct Started {
    round: Location,
    tour: Identity,
}

#[derive(Deserialize)]
struct Location {
    id: String,
    url: String,
}

impl Location {
    fn check(&self) -> Result<(), Failure> {
        checked_id(&self.id)?;
        let Some(path) = self.url.strip_prefix(&format!("{HOST}/broadcast/")) else {
            return Err(Failure::Unexpected);
        };
        let mut parts = path.split('/');
        for _ in 0..2 {
            let slug = parts.next().ok_or(Failure::Unexpected)?;
            if slug.is_empty()
                || slug.len() > 128
                || !slug
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            {
                return Err(Failure::Unexpected);
            }
        }
        if parts.next() != Some(self.id.as_str()) || parts.next().is_some() {
            return Err(Failure::Unexpected);
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct Published {
    games: Vec<Report>,
}

#[derive(Deserialize)]
struct Report {
    moves: Option<u32>,
    error: Option<String>,
}

fn valid(name: &str) -> bool {
    (3..=80).contains(&name.trim().chars().count()) && !name.chars().any(char::is_control)
}

pub fn valid_plan(tournament: &str, round: &str, delay_seconds: u16) -> bool {
    valid(tournament) && valid(round) && delay_seconds <= 3600
}

impl Submission {
    pub(crate) fn send(
        &self,
        client: &Client,
        user_id: Option<&str>,
        token: Option<&str>,
    ) -> Result<Round, Failure> {
        let token = authorised(&self.account, user_id, token)?;
        match &self.operation {
            Operation::Create {
                tournament,
                round,
                delay_seconds,
            } => {
                if !valid_plan(tournament, round, *delay_seconds) {
                    return Err(Failure::Denied);
                }
                let params = form(&[("name", tournament.trim()), ("visibility", "unlisted")]);
                let created: Created = client
                    .ask_json(Call::post(token, "/broadcast/new", &params))
                    .map_err(|error| Failure::from(&error))?;
                checked_id(&created.tour.id)?;
                let path = format!("/broadcast/{}/new", created.tour.id);
                let params = form(&[
                    ("name", round.trim()),
                    ("delay", &delay_seconds.to_string()),
                ]);
                let started: Started = client
                    .ask_json(Call::post(token, &path, &params))
                    .map_err(|error| Failure::from(&error))?;
                started.round.check()?;
                if started.tour.id != created.tour.id {
                    return Err(Failure::Unexpected);
                }
                Ok(Round {
                    id: started.round.id,
                    url: started.round.url,
                    account: self.account.clone(),
                })
            }
            Operation::Publish { round, pgn } => {
                if !self.account.eq_ignore_ascii_case(&round.account) || pgn.is_empty() {
                    return Err(Failure::Denied);
                }
                let path = format!("/api/broadcast/round/{}/push", round.id);
                let result: Published = client
                    .ask_json(Call {
                        body: Body::Pgn(pgn),
                        ..Call::post(token, &path, "")
                    })
                    .map_err(|error| Failure::from(&error))?;
                match result.games.as_slice() {
                    [
                        Report {
                            error: Some(reason),
                            ..
                        },
                    ] => Err(Failure::Refused(reason.clone())),
                    [
                        Report {
                            moves: Some(_),
                            error: None,
                        },
                    ] => Ok(round.clone()),
                    _ => Err(Failure::Unexpected),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::FakeLichess;

    fn create() -> Submission {
        Submission {
            id: RequestId(1),
            account: "Camille".into(),
            operation: Operation::Create {
                tournament: "A & B".into(),
                round: "Club 1".into(),
                delay_seconds: 300,
            },
        }
    }

    #[test]
    fn one_unlisted_round_receives_plain_pgn_only_from_its_owner() {
        let server = FakeLichess::new(&[
            (
                "Post https://lichess.org/broadcast/new",
                200,
                r#"{"tour":{"id":"a1b2c3d4"}}"#,
            ),
            (
                "Post https://lichess.org/broadcast/a1b2c3d4/new",
                200,
                r#"{"tour":{"id":"a1b2c3d4"},"round":{"id":"abcdefgh","url":"https://lichess.org/broadcast/open/first/abcdefgh"}}"#,
            ),
            (
                "Post https://lichess.org/api/broadcast/round/abcdefgh/push",
                200,
                r#"{"games":[{"tags":{},"moves":1}]}"#,
            ),
        ]);
        let client = server.client();
        let round = create()
            .send(&client, Some("camille"), Some("token"))
            .expect("matching account");
        assert_eq!(
            round.url(),
            "https://lichess.org/broadcast/open/first/abcdefgh"
        );
        let pgn = "[Round \"1\"]\n\n1. e4 *";
        let publish = Submission {
            id: RequestId(2),
            account: "Camille".into(),
            operation: Operation::Publish {
                round: round.clone(),
                pgn: pgn.into(),
            },
        };
        assert_eq!(
            publish.send(&client, Some("another"), Some("token")),
            Err(Failure::Denied)
        );
        assert_eq!(
            publish.send(&client, Some("camille"), Some("token")),
            Ok(round)
        );
        let sent = server.asked();
        assert_eq!(sent.len(), 3);
        assert_eq!(sent[0].body, "name=A%20%26%20B&visibility=unlisted");
        assert_eq!(sent[1].body, "name=Club%201&delay=300");
        assert_eq!(sent[2].body, pgn);
        assert!(
            sent[2]
                .headers
                .iter()
                .any(|(k, v)| k == "Content-Type" && v.starts_with("text/plain"))
        );
    }

    #[test]
    fn no_round_created_for_an_invalid_tournament_or_an_untrusted_id() {
        let server = FakeLichess::new(&[(
            "Post https://lichess.org/broadcast/new",
            200,
            r#"{"tour":{"id":"../admin"}}"#,
        )]);
        let client = server.client();
        let mut bad = create();
        if let Operation::Create { delay_seconds, .. } = &mut bad.operation {
            *delay_seconds = 3601;
        }
        assert_eq!(
            bad.send(&client, Some("camille"), Some("token")),
            Err(Failure::Denied)
        );
        assert_eq!(
            create().send(&client, Some("camille"), None),
            Err(Failure::Denied)
        );
        assert!(server.asked().is_empty());
        assert_eq!(
            create().send(&client, Some("camille"), Some("token")),
            Err(Failure::Unexpected)
        );
        assert_eq!(server.asked().len(), 1);
    }
}
