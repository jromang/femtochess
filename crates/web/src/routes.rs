//! The API's addresses, and what answers each.

use std::io::{self, Read};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::api::{
    self, Command, CommandRequest, Folder, Key, Page, Personal, PersonalKind, Record, Rom,
    Training, Upload, WebError,
};
use crate::http::Content;
use crate::personal::{self, StagedRecord};
use crate::{Job, Worker, library};
use femtochess_http_server::Head;
use femtochess_storage::FolderFiles;

/// A command's body: a line of 512 half-moves is the longest.
const MAX_COMMAND: usize = 8192;
/// A question's: a FEN, a program or a language.
const MAX_QUESTION: usize = 1024;
/// How long a file may take to come.
const TRANSFER: Duration = Duration::from_secs(90);

type Outcome = Result<Content, WebError>;
type Handler = fn(&mut Worker, &mut Call<'_>) -> Outcome;

/// A method on an address, under `/api/v1/`.
#[derive(Debug)]
pub(crate) struct Route {
    pub(crate) method: &'static str,
    pub(crate) name: &'static str,
    /// The longest body that is read.
    pub(crate) longest: usize,
    /// Whether it is answered without the key of the paired browser.
    pub(crate) open: bool,
    pub(crate) answer: Handler,
}

const fn get(name: &'static str, answer: Handler) -> Route {
    Route {
        method: "GET",
        name,
        longest: 0,
        open: false,
        answer,
    }
}

const fn post(name: &'static str, longest: usize, answer: Handler) -> Route {
    Route {
        method: "POST",
        name,
        longest,
        open: false,
        answer,
    }
}

/// Every address of the API but the live socket's.
pub(crate) const ROUTES: &[Route] = &[
    get("readers", |worker, _| worker.readers.active()),
    post("readers", MAX_QUESTION, |worker, call| {
        worker.change_reader(api::read(&call.body.whole()?)?, player(call))
    }),
    get("state", |worker, _| {
        worker.tell(Job::State { spectator: false })
    }),
    get("settings", |worker, _| worker.tell(Job::Settings)),
    get("voice", voice),
    get("pgn", |worker, _| worker.tell(Job::Pgn)),
    get("invitation", |worker, _| {
        let link = worker.invitation.as_ref().ok_or(WebError::AccessEnded)?;
        worker.ask(Job::Opponent {
            game: link.game,
            played: None,
        })?;
        Content::json(&Key {
            token: link.token.clone(),
        })
    }),
    Route {
        open: true,
        ..get("opponent", opponent)
    },
    Route {
        open: true,
        ..post("opponent", MAX_QUESTION, opponent)
    },
    get("guest-qr", |worker, call| {
        use qrcodegen::{QrCode, QrCodeEcc};
        let link = format!("http://{}/#watch={}", call.head.get("host"), worker.guest);
        let qr = QrCode::encode_text(&link, QrCodeEcc::Medium).map_err(|error| {
            log::warn!("spectator code unavailable: {error}");
            WebError::NoAnswer
        })?;
        let matrix: Vec<Vec<bool>> = (0..qr.size())
            .map(|y| (0..qr.size()).map(|x| qr.get_module(x, y)).collect())
            .collect();
        Content::json(&matrix)
    }),
    get("guest", |worker, _| {
        let token = worker.guest.clone();
        Content::json(&Key { token })
    }),
    get("games", |worker, call| list(worker, call, Folder::Games)),
    get("repertoires", |worker, call| {
        list(worker, call, Folder::Repertoires)
    }),
    get("file", read_file),
    get("personal", list_personal),
    get("record", read_record),
    get("rom", read_rom),
    Route {
        open: true,
        ..post("pair", 64, pair)
    },
    post("ask", MAX_QUESTION, ask),
    post("command", MAX_COMMAND, command),
    post("train", MAX_COMMAND, train),
    post("games", library::MAX_FILE, |worker, call| {
        upload(worker, call, Folder::Games)
    }),
    post("repertoires", library::MAX_FILE, |worker, call| {
        upload(worker, call, Folder::Repertoires)
    }),
    post("record", personal::MAX_RECORD, restore_record),
    post("rom", personal::MAX_ROM, install_rom),
];

/// The route of a request, if it is one of the API's.
pub(crate) fn find(method: &str, path: &str) -> Option<&'static Route> {
    let name = path.strip_prefix("/api/v1/")?;
    ROUTES
        .iter()
        .find(|route| route.method == method && route.name == name)
}

/// A request on its way to its answer.
#[derive(Debug)]
pub(crate) struct Call<'a> {
    pub(crate) head: &'a Head<'a>,
    /// What the address says after its `?`.
    pub(crate) query: &'a str,
    pub(crate) body: Body<'a>,
}

/// A request's body, which may still be on its way.
#[derive(Debug)]
pub(crate) struct Body<'a> {
    reader: io::Take<io::Chain<&'a [u8], &'a TcpStream>>,
    length: usize,
    deadline: Instant,
    stop: &'a AtomicBool,
}

impl<'a> Body<'a> {
    /// `read` is what came with the head.
    pub(crate) fn new(
        read: &'a [u8],
        stream: &'a TcpStream,
        length: usize,
        stop: &'a AtomicBool,
    ) -> Body<'a> {
        Body {
            reader: read.chain(stream).take(length as u64),
            length,
            deadline: Instant::now() + TRANSFER,
            stop,
        }
    }

    /// Whether some of it was not read.
    pub(crate) fn is_pending(&self) -> bool {
        self.reader.limit() > 0
    }

    /// The whole of it. Its route bounds its length.
    fn whole(&mut self) -> Result<Vec<u8>, WebError> {
        let mut data = vec![0; self.length];
        self.read_exact(&mut data).map_err(interrupted)?;
        Ok(data)
    }
}

impl Read for Body<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.stop.load(Ordering::Acquire) || Instant::now() >= self.deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.reader.read(buf)
    }
}

/// The browser went away, or was too slow.
pub(crate) fn interrupted(error: io::Error) -> WebError {
    log::warn!("web: a transfer interrupted: {error}");
    WebError::TransferFailed
}

fn pair(worker: &mut Worker, call: &mut Call<'_>) -> Outcome {
    // A page of another site cannot send this header without asking first.
    match call.head.get("x-femto") {
        // Checking the access mode never spends a PIN attempt.
        "direct" if call.body.length == 0 => Content::json(&worker.direct_key()),
        "pair" => {
            worker.check_pin_length(call.body.length)?;
            Content::json(&worker.pair(&call.body.whole()?)?)
        }
        _ => Err(WebError::NotUnderstood),
    }
}

// ---- What the application answers ----

fn ask(worker: &mut Worker, call: &mut Call<'_>) -> Outcome {
    let question = api::read(&call.body.whole()?)?;
    worker.tell(Job::Ask(question))
}

fn command(worker: &mut Worker, call: &mut Call<'_>) -> Outcome {
    let CommandRequest { game, command } = api::read(&call.body.whole()?)?;
    if matches!(command, Command::Invite { .. }) {
        let token = crate::key().map_err(|error| {
            log::warn!("cannot issue an invitation: {error}");
            WebError::NoAnswer
        })?;
        let api::Reply::State(state) = worker.ask(Job::Command {
            game,
            command: Box::new(command),
        })?
        else {
            return Err(WebError::NoAnswer);
        };
        worker.invitation = Some(crate::Invitation {
            game: state.id,
            token: token.clone(),
        });
        return Content::json(&Key { token });
    }
    let closing = command == Command::EndInvitation;
    let command: Box<Command> = Box::new(command);
    let response = worker.tell(Job::Command { game, command })?;
    if closing {
        worker.invitation = None;
    }
    Ok(response)
}

fn opponent(worker: &mut Worker, call: &mut Call<'_>) -> Outcome {
    let link = worker.invitation.as_ref().ok_or(WebError::AccessEnded)?;
    let bearer = call.head.get("authorization").strip_prefix("Bearer ");
    if !bearer.is_some_and(|token| crate::same(token, &link.token)) {
        return Err(WebError::AccessEnded);
    }
    let played = match call.head.method {
        "POST" => Some(api::read(&call.body.whole()?)?),
        _ => None,
    };
    worker.tell(Job::Opponent {
        game: link.game,
        played,
    })
}

fn player(call: &Call<'_>) -> Option<String> {
    let key = call.head.get("x-femto-player");
    (!key.is_empty()).then(|| key.to_owned())
}

/// Resolve the tree once per transfer. A switch on the device cannot redirect an upload.
fn files(worker: &Worker, call: &Call<'_>) -> Result<FolderFiles, WebError> {
    directory(
        worker,
        Job::PlayerFiles {
            current: player(call),
        },
    )
}

pub(super) fn directory(worker: &Worker, job: Job) -> Result<FolderFiles, WebError> {
    let card = worker.card().ok_or(WebError::NoCard)?;
    match worker.ask(job)? {
        api::Reply::Directory(Some(path)) => Ok(card.beneath(&path)?),
        api::Reply::Directory(None) => Ok(card.clone()),
        _ => Err(WebError::NoAnswer),
    }
}

/// The repertoire is read and checked here, away from the clock's ticks.
fn train(worker: &mut Worker, call: &mut Call<'_>) -> Outcome {
    let training: Training = api::read(&call.body.whole()?)?;
    let tree = library::opening(
        Some(&files(worker, call)?),
        &training.name,
        &training.digest,
    )?;
    worker.tell(Job::Train {
        current: player(call),
        training,
        tree,
    })
}

// ---- The card ----

fn list(worker: &mut Worker, call: &mut Call<'_>, folder: Folder) -> Outcome {
    let Page { offset } = api::read_query(call.query)?;
    Content::json(&library::list(Some(&files(worker, call)?), folder, offset)?)
}

fn read_file(worker: &mut Worker, call: &mut Call<'_>) -> Outcome {
    let api::Read { folder, name } = api::read_query(call.query)?;
    if !library::allowed(&name) {
        return Err(WebError::InvalidFileName);
    }
    library::open(Some(&files(worker, call)?), folder, &name).map(Content::games)
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct VoiceRequest {
    pack: String,
    part: VoicePart,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum VoicePart {
    Index,
    Sound,
}

/// Check the selection again on both reads, in case the speaker changed mid-transfer.
fn voice(worker: &mut Worker, call: &mut Call<'_>) -> Outcome {
    let request: VoiceRequest = api::read_query(call.query)?;
    let api::Reply::Voice { pack, sound, index } = worker.ask(Job::Voice)? else {
        return Err(WebError::NoAnswer);
    };
    if request.pack != pack {
        return Err(WebError::NotOffered);
    }
    let (path, limit, mime) = match request.part {
        VoicePart::Index => (index, 32 * 1024, "application/json"),
        VoicePart::Sound => (sound, 2 * 1024 * 1024, "audio/ogg"),
    };
    let (folder, name) = path.split_once('/').ok_or(WebError::InvalidFileName)?;
    if name.contains(['/', '\\', ':', '\0']) || pack.is_empty() {
        return Err(WebError::InvalidFileName);
    }
    let file = library::opened(&library::directory(worker.card(), folder)?, name)?;
    if file.length() > limit {
        return Err(WebError::FileTooLarge);
    }
    Ok(Content::File(file, mime))
}

fn upload(worker: &mut Worker, call: &mut Call<'_>, folder: Folder) -> Outcome {
    let upload: Upload = api::read_query(call.query)?;
    if matches!(upload, Upload::Replacement { .. }) {
        worker.ask(Job::MayEditRepertoire)?;
    }
    let length = call.body.length;
    let stop = worker.stop.clone();
    let uploaded = library::upload(
        Some(&files(worker, call)?),
        folder,
        &upload,
        length,
        &mut call.body,
        &stop,
    )?;
    Content::json(&uploaded)
}

fn list_personal(worker: &mut Worker, call: &mut Call<'_>) -> Outcome {
    let Personal { kind } = api::read_query(call.query)?;
    let names = match kind {
        PersonalKind::Config => personal::records(Some(&files(worker, call)?))?,
        PersonalKind::Roms => personal::roms(worker.card())?,
    };
    Content::json(&names)
}

fn read_record(worker: &mut Worker, call: &mut Call<'_>) -> Outcome {
    let Record { name } = api::read_query(call.query)?;
    personal::export_record(Some(&files(worker, call)?), &name).map(Content::Bytes)
}

fn restore_record(worker: &mut Worker, call: &mut Call<'_>) -> Outcome {
    let Record { name } = api::read_query(call.query)?;
    let data = call.body.whole()?;
    let text = str::from_utf8(&data).map_err(|_| WebError::InvalidRecord)?;
    let staged = StagedRecord::prepare(Some(&files(worker, call)?), &name, text)?;
    worker.tell(Job::Restore {
        current: player(call),
        staged,
    })
}

/// Large files wait until nobody plays.
fn read_rom(worker: &mut Worker, call: &mut Call<'_>) -> Outcome {
    let Rom { set } = api::read_query(call.query)?;
    worker.ask(Job::MayMoveRoms)?;
    personal::export_rom(worker.card(), &set).map(Content::Bytes)
}

fn install_rom(worker: &mut Worker, call: &mut Call<'_>) -> Outcome {
    let Rom { set } = api::read_query(call.query)?;
    worker.ask(Job::MayMoveRoms)?;
    let length = call.body.length;
    let stop = worker.stop.clone();
    library::install_rom(worker.card(), &set, length, &mut call.body, &stop)?;
    worker.tell(Job::RomInstalled(set))
}
