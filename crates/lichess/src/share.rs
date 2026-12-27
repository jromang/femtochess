//! Upload once, under the account that the player saw when giving consent.
use crate::{
    HOST,
    client::{Call, Client},
    form,
    service::Failure,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Submission {
    pub account: String,
    pub pgn: String,
}

/// A late response must not replace the link to a different game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RequestId(pub u64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link(String);

impl Link {
    pub fn url(&self) -> &str {
        &self.0
    }
}

pub(crate) fn checked_id(id: &str) -> Result<(), Failure> {
    if id.len() == 8 && id.bytes().all(|c| c.is_ascii_alphanumeric()) {
        Ok(())
    } else {
        Err(Failure::Unexpected)
    }
}

pub(crate) fn authorised<'a>(
    account: &str,
    user_id: Option<&str>,
    token: Option<&'a str>,
) -> Result<&'a str, Failure> {
    if !user_id.is_some_and(|id| !id.is_empty() && id.eq_ignore_ascii_case(account)) {
        return Err(Failure::Denied);
    }
    token.filter(|t| !t.is_empty()).ok_or(Failure::Denied)
}

impl Submission {
    pub(crate) fn send(
        &self,
        client: &Client,
        user_id: Option<&str>,
        token: Option<&str>,
    ) -> Result<Link, Failure> {
        let token = authorised(&self.account, user_id, token)?;
        #[derive(serde::Deserialize)]
        struct Imported {
            id: String,
        }
        let body = form(&[("pgn", &self.pgn)]);
        let game: Imported = client
            .ask_json(Call::post(token, "/api/import", &body))
            .map_err(|error| Failure::from(&error))?;
        // Never put an arbitrary URL from a response on the QR screen.
        checked_id(&game.id)?;
        Ok(Link(format!("{HOST}/{}", game.id)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::FakeLichess;
    const IMPORT: &str = "Post https://lichess.org/api/import";

    fn game() -> Submission {
        Submission {
            account: "Camille".into(),
            pgn: "[White \"Éric\"]\n\n1. e4 {A&B+} 1-0".into(),
        }
    }

    #[test]
    fn imports_once_with_the_headers_and_annotations() {
        let server = FakeLichess::new(&[(
            IMPORT,
            200,
            r#"{"id":"aBCd12Ef","url":"https://invalid.example"}"#,
        )]);
        let link = game()
            .send(&server.client(), Some("camille"), Some("key"))
            .expect("a game ID");
        assert_eq!(link.url(), "https://lichess.org/aBCd12Ef");
        let asked = server.asked();
        assert_eq!(asked.len(), 1);
        assert!(
            asked[0]
                .headers
                .contains(&("Authorization".into(), "Bearer key".into()))
        );
        assert_eq!(
            asked[0].body,
            "pgn=%5BWhite%20%22%C3%89ric%22%5D%0A%0A1.%20e4%20%7BA%26B%2B%7D%201-0"
        );
    }

    #[test]
    fn refuses_anonymous_or_changed_accounts_and_untrusted_links() {
        let server = FakeLichess::new(&[(IMPORT, 200, r#"{"id":"../admin"}"#)]);
        for (user, token) in [
            (Some("camille"), None),
            (Some("another"), Some("key")),
            (None, Some("key")),
        ] {
            assert_eq!(
                game().send(&server.client(), user, token),
                Err(Failure::Denied)
            );
        }
        assert!(server.asked().is_empty());
        assert_eq!(
            game().send(&server.client(), Some("camille"), Some("key")),
            Err(Failure::Unexpected)
        );
        assert_eq!(server.asked().len(), 1);
    }
}
