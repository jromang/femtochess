//! Lichess's help to the analysis: its cloud evaluation (positions it has already analysed),
//! its tablebase (up to 7 pieces) and its opening explorer (the account's token). Never during
//! an online game: the session asks for no analysis there (fair play).

use femtochess_platform::{Http, HttpRequest, Method};
use serde::Deserialize;

use crate::{Error, json, percent_encode};

const CLOUD: &str = "https://lichess.org/api/cloud-eval";
const TABLEBASE: &str = "https://tablebase.lichess.ovh/standard";
const EXPLORER: &str = "https://explorer.lichess.ovh/lichess";

/// The cloud evaluation of a position: its depth and its best lines.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CloudEval {
    pub depth: u32,
    pub pvs: Vec<CloudLine>,
}

/// A line: its moves in UCI, and its evaluation for the side to move, in centipawns or as a
/// mate.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CloudLine {
    pub moves: String,
    pub cp: Option<i32>,
    pub mate: Option<i32>,
}

/// The tablebase's answer: the result for the side to move, its distance to zeroing, and each
/// move with the result for the side that then moves.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TablebaseAnswer {
    /// "win", "cursed-win", "maybe-win", "draw", "maybe-loss", "blessed-loss", "loss", "unknown".
    pub category: String,
    pub dtz: Option<i32>,
    pub moves: Vec<TablebaseMove>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TablebaseMove {
    pub uci: String,
    /// The result for the opponent, who moves next.
    pub category: String,
    pub dtz: Option<i32>,
}

/// What Lichess players played here: how many games, and each move's games by result.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Explorer {
    pub white: u64,
    pub draws: u64,
    pub black: u64,
    pub moves: Vec<ExplorerMove>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ExplorerMove {
    pub uci: String,
    pub san: String,
    pub white: u64,
    pub draws: u64,
    pub black: u64,
}

/// The games of these results; Lichess's own counts, which are only claims.
fn sum(white: u64, draws: u64, black: u64) -> u64 {
    white.saturating_add(draws).saturating_add(black)
}

impl Explorer {
    pub fn games(&self) -> u64 {
        sum(self.white, self.draws, self.black)
    }
}

impl ExplorerMove {
    pub fn games(&self) -> u64 {
        sum(self.white, self.draws, self.black)
    }
}

/// The explorer's rating groups (each from its value to the next).
pub const RATING_GROUPS: [u32; 9] = [0, 1000, 1200, 1400, 1600, 1800, 2000, 2200, 2500];

/// The rating group of `elo`: its lower bound, and its upper one (none for the last).
pub fn rating_group(elo: u32) -> (u32, Option<u32>) {
    let at = RATING_GROUPS.iter().rposition(|&g| g <= elo).unwrap_or(0);
    (RATING_GROUPS[at], RATING_GROUPS.get(at + 1).map(|g| g - 1))
}

fn get<T: serde::de::DeserializeOwned>(
    http: &dyn Http,
    url: &str,
    token: Option<&str>,
) -> Result<Option<T>, Error> {
    let auth = token.map(|t| format!("Bearer {t}"));
    let mut headers = vec![("Accept", "application/json")];
    if let Some(auth) = auth.as_deref() {
        headers.push(("Authorization", auth));
    }
    let response = http.send(&HttpRequest {
        method: Method::Get,
        url,
        headers: &headers,
        body: &[],
    })?;
    // Not analysed in the cloud, not in the tables.
    if response.status == 404 {
        return Ok(None);
    }
    json(response).map(Some)
}

/// The cloud evaluation of `fen`, its `lines` best lines; `None` if Lichess has none.
pub fn cloud_eval(http: &dyn Http, fen: &str, lines: usize) -> Result<Option<CloudEval>, Error> {
    let url = format!(
        "{CLOUD}?fen={}&multiPv={}",
        percent_encode(fen),
        lines.max(1)
    );
    get(http, &url, None)
}

/// The tablebase's answer for `fen` (7 pieces at most).
pub fn tablebase(http: &dyn Http, fen: &str) -> Result<Option<TablebaseAnswer>, Error> {
    let url = format!("{TABLEBASE}?fen={}", percent_encode(fen));
    get(http, &url, None)
}

/// What Lichess players of the rating group of `elo` played from `fen`, in rapid and classical
/// games.
pub fn explorer(
    http: &dyn Http,
    token: &str,
    fen: &str,
    elo: u32,
) -> Result<Option<Explorer>, Error> {
    let (group, _) = rating_group(elo);
    let url = format!(
        "{EXPLORER}?fen={}&speeds=rapid,classical&ratings={group}&moves=4&topGames=0&recentGames=0",
        percent_encode(fen)
    );
    get(http, &url, Some(token))
}

/// One position's help from Lichess, all that it gave.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Help {
    pub cloud: Option<CloudEval>,
    pub tablebase: Option<TablebaseAnswer>,
    pub explorer: Option<Explorer>,
}

/// What to ask Lichess about a position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub fen: String,
    /// Few enough pieces for the tablebase (7 at most).
    pub tablebase: bool,
    /// The explorer, with this player's rating group (signed in only).
    pub explorer: Option<u32>,
}

/// Asks Lichess what `ask` says; a service that fails gives nothing.
pub fn help(http: &dyn Http, token: Option<&str>, ask: &Ask) -> Help {
    let tablebase = ask
        .tablebase
        .then(|| tablebase(http, &ask.fen).ok().flatten())
        .flatten();
    Help {
        // The tablebase knows better than the cloud.
        cloud: match tablebase {
            Some(_) => None,
            None => cloud_eval(http, &ask.fen, 3).ok().flatten(),
        },
        explorer: match (token, ask.explorer) {
            (Some(token), Some(elo)) => explorer(http, token, &ask.fen, elo).ok().flatten(),
            _ => None,
        },
        tablebase,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::FakeHttp;

    const START_E4: &str = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";

    /// The answers as Lichess gave them (2026-12-14).
    #[test]
    fn reads_lichess_answers() {
        let http = FakeHttp::new(&[
            (
                "Get https://lichess.org/api/cloud-eval",
                200,
                r#"{"fen":"x","knodes":119133,"depth":60,"pvs":[{"moves":"e7e5 g1f3","cp":22},{"moves":"c7c6 d2d4","mate":-3}]}"#,
            ),
            (
                "Get https://tablebase.lichess.ovh/standard",
                200,
                r#"{"checkmate":false,"dtz":-2,"precise_dtz":-2,"dtm":-32,"category":"loss","moves":[{"uci":"d1d2","san":"Kd2","dtz":1,"category":"win"}]}"#,
            ),
            (
                "Get https://explorer.lichess.ovh/lichess",
                200,
                r#"{"white":10,"draws":5,"black":5,"moves":[{"uci":"e7e5","san":"e5","white":6,"draws":2,"black":2,"averageRating":1500}],"opening":null}"#,
            ),
        ]);
        let cloud = cloud_eval(&http, START_E4, 3)
            .expect("answer")
            .expect("an evaluation");
        assert_eq!(cloud.depth, 60);
        assert_eq!(cloud.pvs[0].cp, Some(22));
        assert_eq!(cloud.pvs[1].mate, Some(-3));
        let tb = tablebase(&http, "8/8/8/4k3/8/8/2P5/R2K3r w - - 0 1")
            .expect("answer")
            .expect("in the tables");
        assert_eq!((tb.category.as_str(), tb.dtz), ("loss", Some(-2)));
        assert_eq!(tb.moves[0].category, "win");
        let explorer = explorer(&http, "token", START_E4, 1500)
            .expect("answer")
            .expect("games");
        assert_eq!((explorer.games(), explorer.moves[0].games()), (20, 10));
        let asked = http.asked.lock().expect("asked");
        let (_, url, headers, _) = &asked[2];
        assert!(url.contains("ratings=1400"), "{url}");
        assert!(url.contains("fen=rnbqkbnr%2Fpppppppp"), "{url}");
        assert!(
            headers
                .iter()
                .any(|(k, v)| k == "Authorization" && v == "Bearer token")
        );
    }

    #[test]
    fn nothing_known_is_none() {
        let http = FakeHttp::new(&[("Get https://lichess.org/api/cloud-eval", 404, "")]);
        assert_eq!(cloud_eval(&http, START_E4, 3).expect("answer"), None);
    }

    /// The tablebase first; then no cloud. Without a token, no explorer.
    #[test]
    fn help_asks_what_is_worth_asking() {
        let http = FakeHttp::new(&[
            (
                "Get https://tablebase.lichess.ovh/standard",
                200,
                r#"{"category":"draw","dtz":0,"moves":[]}"#,
            ),
            ("Get https://lichess.org/api/cloud-eval", 404, ""),
        ]);
        let ask = Ask {
            fen: "8/8/8/4k3/8/8/8/R2K4 w - - 0 1".into(),
            tablebase: true,
            explorer: Some(1500),
        };
        let help = help(&http, None, &ask);
        assert!(help.tablebase.is_some() && help.cloud.is_none() && help.explorer.is_none());
        assert_eq!(http.asked.lock().expect("asked").len(), 1);
    }

    #[test]
    fn rating_groups() {
        assert_eq!(rating_group(1500), (1400, Some(1599)));
        assert_eq!(rating_group(600), (0, Some(999)));
        assert_eq!(rating_group(2600), (2500, None));
    }
}
