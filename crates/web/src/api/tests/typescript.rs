//! Writes the page's types from the Rust ones. After a change of either the types or the routes:
//!
//! ```sh
//! WRITE_API_TYPES=1 cargo test -p femtochess-web the_page_s_types
//! ```

use std::fmt::Write as _;
use std::path::Path;

use ts_rs::{Config, TS};

use crate::api::{
    Anchor, Answer, Availability, Candidate, Choice, ColorChoice, Command, CommandRequest,
    Comparison, Confirmation, DeviceProfile, EloRange, Engine, EngineLine, ErrorBody, Exploration,
    Folder, Key, Offer, Page, Personal, PersonalKind, Phase, PlayerChoice, PlayerStatus, Profile,
    Profiles, Program, Progress, PuzzleProgress, Question, Read, Record, Rom, Sample, Settings,
    Side, Sound, State, Talk, TrainedSide, Training, TreeMove, Tutor, Updates, Upload, Uploaded,
    Verdict, WebError,
};

const HEADER: &str = "\
// What the board and the page say to each other. Generated from crates/web/src/api by the crate's
// tests, which say how when it is stale. Do not edit.
";

/// The declarations written so far.
struct Declarations {
    config: Config,
    text: String,
}

impl Declarations {
    fn add<T: TS + 'static + ?Sized>(&mut self) -> &mut Self {
        self.text.push('\n');
        if let Some(docs) = T::docs() {
            self.text.push_str(&docs);
        }
        let declaration = T::decl(&self.config);
        for line in format!("export {declaration}").lines() {
            writeln!(self.text, "{}", line.trim_end()).expect("a text should take more");
        }
        self
    }

    fn add_names<'a>(&mut self, docs: &str, name: &str, values: impl Iterator<Item = &'a str>) {
        let values: Vec<_> = values.map(|value| format!("\"{value}\"")).collect();
        let values = values.join(" | ");
        writeln!(self.text, "\n/** {docs} */\nexport type {name} = {values};")
            .expect("a text should take more");
    }
}

/// The whole file.
fn declarations() -> String {
    let mut all = Declarations {
        // JSON's numbers: none of ours comes near what a browser counts exactly.
        config: Config::new().with_large_int("number"),
        text: HEADER.to_owned(),
    };
    all.add::<Question>()
        .add::<super::super::PanelInput>()
        .add::<super::super::PanelState>()
        .add::<super::super::PanelDisplay>()
        .add::<super::super::Calibration>()
        .add::<super::super::Broadcast>()
        .add::<super::super::EngineSearch>()
        .add::<super::super::EngineResult>()
        .add::<CommandRequest>()
        .add::<crate::api::BookOptions>()
        .add::<Anchor>()
        .add::<Confirmation>()
        .add::<Comparison>()
        .add::<Command>()
        .add::<Training>()
        .add::<TrainedSide>()
        .add::<super::super::Subsystem>()
        .add::<super::super::Severity>()
        .add::<super::super::Diagnostic>()
        .add::<super::super::LogEntry>()
        .add::<super::super::LogPage>()
        .add::<Answer>()
        .add::<ErrorBody>()
        .add::<crate::api::VintageMachine>()
        .add::<crate::api::VintageTurn>()
        .add::<crate::api::VintageReply>()
        .add::<WebError>();
    all.add::<Folder>()
        .add::<Page>()
        .add::<Read>()
        .add::<Upload>()
        .add::<Uploaded>()
        .add::<Personal>()
        .add::<PersonalKind>()
        .add::<Record>()
        .add::<Rom>()
        .add::<crate::api::RomImport>()
        .add::<crate::api::Permission>()
        .add::<crate::api::ReaderChange>()
        .add::<crate::api::Access>()
        .add::<Key>();
    all.add::<State>()
        .add::<crate::api::Lesson>()
        .add::<Side>()
        .add::<Phase>()
        .add::<Settings>()
        .add::<Engine>()
        .add::<ColorChoice>()
        .add::<Tutor>()
        .add::<Sound>()
        .add::<Talk>()
        .add::<Choice>()
        .add::<Profiles>()
        .add::<PlayerStatus>()
        .add::<PlayerChoice>()
        .add::<Profile>()
        .add::<DeviceProfile>()
        .add::<Program>()
        .add::<Availability>()
        .add::<Updates>()
        .add::<super::super::Installed>()
        .add::<super::super::Verification>()
        .add::<Offer>();
    all.add::<Progress>()
        .add::<PuzzleProgress>()
        .add::<Exploration>()
        .add::<Candidate>()
        .add::<Sample>()
        .add::<EloRange>()
        .add::<TreeMove>()
        .add::<EngineLine>()
        .add::<Verdict>();
    for (docs, name, method) in [
        ("What `GET /api/v1/…` answers.", "Readable", "GET"),
        ("What `POST /api/v1/…` takes.", "Writable", "POST"),
    ] {
        let routes = crate::routes::ROUTES.iter();
        let routes = routes.filter(|route| route.method == method);
        all.add_names(docs, name, routes.map(|route| route.name));
    }
    all.text
}

#[test]
fn the_page_s_types_are_those_of_the_board() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/api-types.d.ts");
    let wanted = declarations();
    if std::env::var_os("WRITE_API_TYPES").is_some() {
        std::fs::write(&path, wanted).expect("the types should be written");
        return;
    }
    let kept = std::fs::read_to_string(&path).expect("the types should be there");
    assert!(
        kept == wanted,
        "{} is stale: WRITE_API_TYPES=1 cargo test -p femtochess-web the_page_s_types",
        path.display()
    );
}
