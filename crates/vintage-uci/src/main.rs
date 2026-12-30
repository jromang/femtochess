//! A UCI process owns one machine. Only the event loop writes the protocol.
mod options;
mod protocol;

use std::io::{self, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use femtochess_engines::{
    Choice, EngineError, SearchResult, uci,
    worker::{EngineWorker, Reply},
};
use femtochess_platform::{ThreadClass, Threads};
use femtochess_remote::LineReader;
use options::Options;
use protocol::{Command, Game};
use shakmaty::Position;

struct Host;

impl Threads for Host {
    fn spawn(
        &self,
        class: ThreadClass,
        run: Box<dyn FnOnce() + Send>,
    ) -> io::Result<JoinHandle<()>> {
        std::thread::Builder::new()
            .name(class.name().into())
            .stack_size(8 << 20)
            .spawn(run)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Ticket(u64);

struct Machine {
    worker: EngineWorker<Ticket>,
    replies: Receiver<Reply<Ticket>>,
}

impl Machine {
    fn load(options: &Options) -> Result<Self, Box<dyn std::error::Error>> {
        let engine = options.build()?;
        let (send, replies) = mpsc::channel();
        let worker =
            EngineWorker::spawn_on(engine, send, |run| Host.spawn(ThreadClass::Engine, run))?;
        Ok(Self { worker, replies })
    }
}

enum Search {
    Idle,
    Working {
        ticket: Ticket,
        limit: protocol::Deadline,
    },
    Held(Result<Option<SearchResult>, EngineError>),
}

struct Session {
    options: Options,
    machine: Option<Machine>,
    game: Option<Game>,
    counter: Ticket,
    search: Search,
}

fn message(out: &mut dyn Write, reason: impl std::fmt::Display) -> io::Result<()> {
    let text = reason.to_string().replace(['\r', '\n'], " ");
    writeln!(out, "info string {text}")
}

fn no_move(out: &mut dyn Write, reason: impl std::fmt::Display) -> io::Result<()> {
    message(out, reason)?;
    writeln!(out, "{}", uci::bestmove_line(None, None))
}

impl Session {
    fn new() -> Self {
        Self {
            options: Options::new(options::default_folder()),
            machine: None,
            game: Some(Game::default()),
            counter: Ticket(0),
            search: Search::Idle,
        }
    }

    fn answer(
        &self,
        result: Result<Option<SearchResult>, EngineError>,
        out: &mut dyn Write,
    ) -> io::Result<()> {
        match result {
            Ok(Some(found))
                if self
                    .game
                    .as_ref()
                    .is_some_and(|game| game.position.is_legal(found.best)) =>
            {
                writeln!(
                    out,
                    "{}",
                    uci::bestmove_line(Some(found.best), found.ponder)
                )
            }
            Ok(Some(_)) => no_move(out, "error illegal machine reply"),
            Ok(None) => no_move(out, "resign"),
            Err(e) => no_move(out, format_args!("error {e}")),
        }
    }

    fn stop(&mut self, out: &mut dyn Write) -> io::Result<()> {
        match std::mem::replace(&mut self.search, Search::Idle) {
            Search::Idle => Ok(()),
            Search::Held(result) => self.answer(result, out),
            Search::Working { .. } => {
                if let Some(machine) = &mut self.machine {
                    machine.worker.cancel();
                }
                no_move(out, "stopped before the machine gave a move")
            }
        }
    }

    fn poll(&mut self, now: Instant, out: &mut dyn Write) -> io::Result<()> {
        let Search::Working { ticket, limit } = self.search else {
            return Ok(());
        };
        let Some(machine) = &mut self.machine else {
            return Err(io::Error::other("missing engine worker"));
        };
        loop {
            match machine.replies.try_recv() {
                Ok(reply) if reply.id != ticket => {}
                Ok(reply) => {
                    let result = reply.result.map(|choice| choice.map(Choice::result));
                    if matches!(limit, protocol::Deadline::Infinite) {
                        self.search = Search::Held(result);
                        return Ok(());
                    }
                    self.search = Search::Idle;
                    return self.answer(result, out);
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.machine = None;
                    self.search = Search::Idle;
                    return no_move(out, "error engine worker stopped");
                }
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        if matches!(limit, protocol::Deadline::At(at) if now >= at) {
            machine.worker.cancel();
            self.search = Search::Idle;
            return no_move(out, "error time limit expired before the machine replied");
        }
        Ok(())
    }

    fn go(&mut self, args: &str, now: Instant, out: &mut dyn Write) -> io::Result<()> {
        let Some(game) = &self.game else {
            return no_move(out, "error set a legal position first");
        };
        if !self.options.accepts_setup() && game.setup() {
            return no_move(
                out,
                "error this machine needs the moves from the starting position",
            );
        }
        let request = match protocol::search(args, game.position.turn(), now) {
            Ok(request) => request,
            Err(e) => return no_move(out, format_args!("error {e}")),
        };
        if game.position.is_game_over() {
            return no_move(out, "game over");
        }
        let machine = match &mut self.machine {
            Some(machine) => machine,
            slot @ None => match Machine::load(&self.options) {
                Ok(machine) => slot.insert(machine),
                Err(e) => return no_move(out, format_args!("error {e}")),
            },
        };
        self.counter.0 = self.counter.0.wrapping_add(1);
        machine.worker.search(
            self.counter,
            game.position.clone(),
            game.history.clone(),
            request.limits,
        );
        self.search = Search::Working {
            ticket: self.counter,
            limit: request.deadline,
        };
        Ok(())
    }

    fn handle(
        &mut self,
        command: Command<'_>,
        now: Instant,
        out: &mut dyn Write,
    ) -> io::Result<()> {
        match command {
            Command::Uci => options::describe(out),
            Command::Ready => writeln!(out, "readyok"),
            Command::Stop => self.stop(out),
            Command::Ignore => Ok(()),
            Command::Quit => Ok(()),
            _ if !matches!(self.search, Search::Idle) => {
                message(out, "error stop the current search first")
            }
            Command::Set(args) => {
                self.machine = None;
                match self.options.set(args) {
                    Ok(()) => Ok(()),
                    Err(e) => message(out, format_args!("error {e}")),
                }
            }
            Command::New => {
                self.machine = None;
                self.game = Some(Game::default());
                Ok(())
            }
            Command::Position(args) => match Game::read(args) {
                Ok(game) => {
                    self.game = Some(game);
                    Ok(())
                }
                Err(e) => {
                    self.game = None;
                    message(out, format_args!("error {e}"))
                }
            },
            Command::Go(args) => self.go(args, now, out),
        }
    }
}

fn read_input(send: mpsc::SyncSender<String>) {
    let mut input = io::stdin().lock();
    let mut reader = LineReader::default();
    loop {
        match reader.read_line(&mut input) {
            Ok(Some(line)) => {
                let quit = matches!(Command::parse(&line), Command::Quit);
                if send.send(line).is_err() || quit {
                    break;
                }
            }
            Ok(None) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(e) => {
                eprintln!("UCI input: {e}");
                break;
            }
        }
    }
}

fn main() -> io::Result<()> {
    let (send, input) = mpsc::sync_channel(4);
    let reader = Host.spawn(ThreadClass::Computers, Box::new(move || read_input(send)))?;
    let mut session = Session::new();
    let mut out = io::stdout().lock();
    loop {
        session.poll(Instant::now(), &mut out)?;
        out.flush()?;
        let line = if matches!(session.search, Search::Working { .. }) {
            match input.recv_timeout(Duration::from_millis(2)) {
                Ok(line) => line,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            let Ok(line) = input.recv() else {
                break;
            };
            line
        };
        let command = Command::parse(&line);
        if matches!(command, Command::Quit) {
            break;
        }
        session.poll(Instant::now(), &mut out)?;
        session.handle(command, Instant::now(), &mut out)?;
    }
    drop(session);
    reader
        .join()
        .map_err(|_| io::Error::other("UCI reader failed"))
}
