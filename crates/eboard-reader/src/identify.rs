//! Which board is behind the IDs of a USB-serial chip.

use std::time::Duration;

use femtochess_eboard_proto::saitek_osa::{self, OPEN, RETRY_OPEN};
use femtochess_eboard_proto::{Command, Decoder, Message, Protocol};
use femtochess_platform::{BoardKind, BoardLink};

use crate::{BoardEvent, End, LISTEN, Lost, POLL, Reader, protocol_for};

/// How long an e-board takes at most to send its dump.
const DUMP: Duration = Duration::from_secs(1);

/// The speeds a Saitek OSA can be set to, in the order they are tried.
const OSA_RATES: [u32; 4] = [1200, 9600, 4800, 2400];

/// How long it takes at most to greet.
const GREETING: Duration = Duration::from_secs(1);

/// The same for its second chance: `PicoChess` allows 3.5 s for OPEN on slower modules.
const SECOND_GREETING: Duration = Duration::from_millis(3500);

/// A board that may be there, and the protocol that would tell it.
type Candidate = (BoardKind, Box<dyn Protocol>);

impl Reader<'_> {
    /// Repeat discovery until a board answers, reporting the loss once. Only candidates
    /// on the same line hear each other's answers.
    pub(crate) fn identify(
        &mut self,
        link: &mut dyn BoardLink,
        candidates: &[BoardKind],
    ) -> Result<BoardKind, End> {
        // The FT232 opens on the e-board line. Only the protocols at 38400
        // should hear each other's replies. CH34x probes just the e-board.
        let (probe_dump, standard) = match candidates {
            [BoardKind::EBoard, rest @ ..] if !rest.is_empty() => (true, rest),
            _ => (false, candidates),
        };
        let bauerino = candidates == [BoardKind::Bauerino];
        let osa = candidates.contains(&BoardKind::SaitekOsa);
        loop {
            if probe_dump {
                if self.find_eboard(link)? {
                    let note = "probe: e-board answers at 9600 baud".into();
                    return self.found(BoardKind::EBoard, note);
                }
                link.set_serial(38400, false)?;
            }
            let mut tried: Vec<Candidate> = standard
                .iter()
                .filter(|&&kind| kind != BoardKind::SaitekOsa)
                .filter_map(|&kind| protocol_for(kind).map(|p| (kind, p)))
                .collect();
            if tried.is_empty() {
                return Ok(link.kind());
            }
            if let Some(kind) = self.ask_each(link, &mut tried, bauerino)? {
                return self.found(kind, format!("probe: {kind} answers"));
            }
            if osa && let Some(baud) = self.find_osa(link)? {
                let note = format!("probe: Saitek OSA answers at {baud} baud");
                return self.found(BoardKind::SaitekOsa, note);
            }
            // The line of the next round's first question.
            if probe_dump {
                link.set_serial(9600, true)?;
            } else if bauerino {
                link.set_serial(38400, true)?;
            } else if osa {
                link.set_serial(38400, false)?;
            }
            if !self.unanswered {
                self.unanswered = true;
                let why = Lost::Unanswered(candidates.to_vec());
                self.send(BoardEvent::Disconnected(why))?;
            }
        }
    }

    fn found(&mut self, kind: BoardKind, note: String) -> Result<BoardKind, End> {
        self.unanswered = false;
        self.send(BoardEvent::Note(note))?;
        Ok(kind)
    }

    /// First the listening, then each candidate's probe, which all of them hear answered: the one
    /// that recognises its board.
    fn ask_each(
        &mut self,
        link: &mut dyn BoardLink,
        tried: &mut [Candidate],
        bauerino: bool,
    ) -> Result<Option<BoardKind>, End> {
        let listened = self.now() + LISTEN;
        if let Some(kind) = self.hear(link, tried, listened)? {
            return Ok(Some(kind));
        }
        for turn in 0..tried.len() {
            let begun = self.now();
            // The Bauerino manual specifies 38400, but the Windows
            // captures also show reports at 9600 with DTR high.
            // Listen at both speeds without sending any commands.
            if bauerino {
                link.set_serial(9600, true)?;
            }
            let (_, probe) = &mut tried[turn];
            probe.probe(begun);
            for message in probe.outgoing(begun) {
                link.write(&message)?;
            }
            let until = begun + probe.probe_time();
            if let Some(kind) = self.hear(link, tried, until)? {
                return Ok(Some(kind));
            }
        }
        Ok(None)
    }

    /// Hears the board until then: the candidate that recognises it.
    fn hear(
        &mut self,
        link: &mut dyn BoardLink,
        tried: &mut [Candidate],
        until: Duration,
    ) -> Result<Option<BoardKind>, End> {
        let mut buf = [0u8; 512];
        while self.now() < until {
            self.take_requests();
            let n = link.read(&mut buf, POLL)?;
            let now = self.now();
            if n > 0 {
                for (_, protocol) in tried.iter_mut() {
                    protocol.receive(&buf[..n], now);
                }
            }
            if let Some((kind, _)) = tried.iter().find(|(_, p)| p.recognised()) {
                return Ok(Some(*kind));
            }
        }
        Ok(None)
    }

    /// A complete dump identifies a DGT even without a trademark. Ignore noise,
    /// partial frames and replies from other protocols on the same converter.
    fn find_eboard(&mut self, link: &mut dyn BoardLink) -> Result<bool, End> {
        let mut decoder = Decoder::new();
        let mut buf = [0; 128];
        link.write(&[Command::SendBoard.byte()])?;
        let until = self.now() + DUMP;
        while self.now() < until {
            self.take_requests();
            let n = link.read(&mut buf, POLL)?;
            let messages = decoder.feed(&buf[..n]);
            if messages.iter().any(|m| matches!(m, Message::BoardDump(_))) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Only FTDI adapters reach this step, after the 38400 baud probes.
    /// Wait for both identification and the prompt before opening a session.
    fn find_osa(&mut self, link: &mut dyn BoardLink) -> Result<Option<u32>, End> {
        for baud in OSA_RATES {
            link.set_serial(baud, false)?;
            if self.osa_greets(link)? {
                return Ok(Some(baud));
            }
        }
        Ok(None)
    }

    /// Whether a Saitek OSA greets at the line's speed.
    fn osa_greets(&mut self, link: &mut dyn BoardLink) -> Result<bool, End> {
        use saitek_osa::Event;
        let mut buf = [0; 512];
        link.write(OPEN)?;
        let mut decoder = saitek_osa::Decoder::default();
        let mut greeted = false;
        let mut refused = false;
        let mut retried = false;
        let mut until = self.now() + GREETING;
        while self.now() < until {
            let n = link.read(&mut buf, POLL)?;
            for &byte in &buf[..n] {
                match decoder.push(byte) {
                    Some(Event::Greeting(_)) => greeted = true,
                    Some(Event::Refused) => refused = true,
                    Some(Event::Ready) if refused && !retried => {
                        // A real Renaissance can reject the first command after
                        // the baud change. Its prompt gives us a clean line.
                        link.write(RETRY_OPEN)?;
                        retried = true;
                        refused = false;
                        greeted = false;
                        until = self.now() + SECOND_GREETING;
                    }
                    Some(Event::Ready) if greeted && !refused => return Ok(true),
                    _ => (),
                }
            }
        }
        Ok(false)
    }
}
