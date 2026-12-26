//! A session with a board: its protocol started, its readings turned into events, the
//! application's lights and moves sent.

use std::convert::Infallible;
use std::time::Duration;

use femtochess_eboard_proto::certabo::is_start;
use femtochess_eboard_proto::{Field, Protocol, Reading};
use femtochess_platform::{BoardKind, BoardLink, LinkError};
use shakmaty::CastlingMode;

use crate::debounce::Debouncer;
use crate::{BoardEvent, Codes, End, EngineMove, Followed, POLL, Reader};

impl EngineMove {
    fn notation(&self) -> String {
        match self.mv.castling_side() {
            Some(side) if side.is_king_side() => "O-O".into(),
            Some(_) => "O-O-O".into(),
            None => self.mv.to_uci(CastlingMode::Standard).to_string(),
        }
    }
}

pub(crate) struct Session<'s, 'r> {
    reader: &'s mut Reader<'r>,
    link: &'s mut dyn BoardLink,
    protocol: &'s mut dyn Protocol,
    /// The event that says this board's positions.
    snapshot: fn(Codes) -> BoardEvent,
    debouncer: Debouncer,
    /// The board has a name: its own, or its protocol's as its first position comes.
    named: bool,
}

impl<'s, 'r> Session<'s, 'r> {
    pub(crate) fn start(
        reader: &'s mut Reader<'r>,
        link: &'s mut dyn BoardLink,
        kind: BoardKind,
        protocol: &'s mut dyn Protocol,
    ) -> Session<'s, 'r> {
        let now = reader.now();
        protocol.start(now);
        // The lights as the application last asked (none: off, whatever an earlier session left).
        reader.take_requests();
        // Only the lights survive reconnects. A request still on the channel
        // can predate disconnection and must not run on the next board.
        reader.engine_move = None;
        reader.diagram = None;
        let mut session = Session {
            snapshot: match kind {
                BoardKind::SaitekOsa => BoardEvent::LogicalPieces,
                _ => BoardEvent::Pieces,
            },
            debouncer: Debouncer::new(protocol.debounce()),
            named: false,
            reader,
            link,
            protocol,
        };
        session.show_lights(now);
        session
    }

    pub(crate) fn read(mut self) -> Result<Infallible, End> {
        let mut buf = [0u8; 512];
        loop {
            let now = self.reader.now();
            self.obey(now)?;
            if let Some(reason) = self.protocol.failure(now) {
                return Err(LinkError::Io(std::io::Error::other(reason)).into());
            }
            if let Some(engine) = self.reader.engine_move.take() {
                self.protocol
                    .engine_move(&engine.notation(), &engine.before, engine.flip_opening);
            }
            for message in self.protocol.outgoing(now) {
                self.link.write(&message)?;
            }
            let n = self.link.read(&mut buf, POLL)?;
            let now = self.reader.now();
            if n > 0 {
                for reading in self.protocol.receive(&buf[..n], now) {
                    self.tell(reading, now)?;
                }
            }
            if let Some(codes) = self.debouncer.due(now) {
                self.reader.send((self.snapshot)(codes))?;
            }
        }
    }

    /// Takes what the application asks: the lights, and a diagram to follow.
    fn obey(&mut self, now: Duration) -> Result<(), End> {
        let mut changed = self.reader.take_requests();
        let diagram = self.reader.diagram.take();
        if let (Some(position), Some(followed)) = (diagram, &mut self.reader.followed) {
            // A pending reading belongs to the old game.
            self.debouncer = Debouncer::new(self.protocol.debounce());
            let setup = followed.sentio.setup(*position);
            followed.started = true;
            followed.differ = setup.lights.unwrap_or_default();
            changed = true;
            for codes in setup.positions {
                self.reader.send((self.snapshot)(codes))?;
            }
        }
        if changed {
            self.show_lights(now);
        }
        Ok(())
    }

    /// Lights what the application asked, and where an occupancy-only board differs from its
    /// game.
    fn show_lights(&mut self, now: Duration) {
        let mut fields = self.reader.lights.clone();
        if let Some(followed) = &self.reader.followed {
            for field in &followed.differ {
                if !fields.contains(field) {
                    fields.push(*field);
                }
            }
        }
        self.protocol.lights(&fields, now);
    }

    /// Tells the application what the board said.
    fn tell(&mut self, reading: Reading, now: Duration) -> Result<(), End> {
        let event = match reading {
            Reading::Pieces(codes) => return self.position(codes, now),
            Reading::Occupancy(occupied) => return self.occupancy(occupied, now),
            Reading::Identified(trademark) => {
                self.named = true;
                BoardEvent::Connected { trademark }
            }
            Reading::Battery { percent, charging } => BoardEvent::Note(format!(
                "{}: battery {percent} %{}",
                self.protocol.name(),
                if charging { ", charging" } else { "" }
            )),
            Reading::Draw => BoardEvent::Draw,
            Reading::Note(note) => BoardEvent::Note(note),
        };
        self.reader.send(event)
    }

    /// Follows the game of a board that senses occupancy only.
    fn occupancy(&mut self, occupied: [bool; Field::COUNT], now: Duration) -> Result<(), End> {
        let followed = self.reader.followed.get_or_insert_with(Followed::default);
        let seen = followed.sentio.occupied(&occupied);
        let mut positions = Vec::new();
        for codes in seen.positions {
            followed.started |= is_start(&codes);
            if followed.started {
                positions.push(codes);
            }
        }
        if let Some(differ) = seen.lights {
            followed.differ = differ;
            self.show_lights(now);
        }
        self.reader.send(BoardEvent::Occupancy(occupied))?;
        for codes in positions {
            self.position(codes, now)?;
        }
        Ok(())
    }

    /// A position the board shows, said once it has settled.
    fn position(&mut self, codes: Codes, now: Duration) -> Result<(), End> {
        if !self.named {
            self.named = true;
            let trademark = self.protocol.name().to_string();
            self.reader.send(BoardEvent::Connected { trademark })?;
        }
        match self.debouncer.update(codes, now) {
            Some(codes) => self.reader.send((self.snapshot)(codes)),
            None => Ok(()),
        }
    }
}
