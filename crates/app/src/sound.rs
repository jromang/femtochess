//! What the loudspeaker plays: the cues, and the voice that says the moves.

use std::sync::Arc;

use femtochess_audio::player::{Player, Voice};
use femtochess_audio::{Cue, Level, cue_for, voice};
use femtochess_core::preferences::{Preferences, SoundLevel, Speak};
use femtochess_core::session::Announcement;
use femtochess_platform::{Files, Threads};
use femtochess_storage::FolderFiles;
use log::{info, warn};

use crate::{OpenSpeaker, Overrides};

pub(super) enum MoveVoice {
    Speaker(Speak),
    Phone,
}

/// The voice wanted.
#[derive(Debug)]
pub(crate) enum VoiceChoice {
    /// The preferences'.
    Preferred,
    /// The host's over the preferences' (`None`: silent), until one is chosen on the screen.
    Forced(Option<String>),
}

impl VoiceChoice {
    pub(crate) fn of(forced: &Overrides) -> VoiceChoice {
        let forced = forced.voice.clone();
        forced.map_or(VoiceChoice::Preferred, VoiceChoice::Forced)
    }
}

/// The loudspeaker, its level and its voice.
pub(crate) struct Sound {
    /// Its cues, and its voice on a thread of its own: none without a loudspeaker, or when the
    /// sounds were off at the start.
    speaker: Option<Player>,
    level: Level,
    /// The level forced over the preferences', until the end.
    forced: Option<Level>,
    /// The name of the voice that the loudspeaker holds.
    voice: Option<String>,
    choice: VoiceChoice,
}

impl Sound {
    pub(crate) fn busy(&mut self) -> bool {
        self.speaker
            .as_mut()
            .is_some_and(|p| !p.decoded() || p.busy())
    }

    /// Opens the loudspeaker there is, unless the sounds are off.
    pub(crate) fn open(
        speaker: Option<OpenSpeaker>,
        preferred: SoundLevel,
        forced: Option<Level>,
        choice: VoiceChoice,
        threads: &Arc<dyn Threads>,
    ) -> Sound {
        let level = forced.unwrap_or(sound_level(preferred));
        let output = speaker
            .filter(|_| level != Level::Off)
            .and_then(|open| open().map_err(|e| warn!("no sound: {e}")).ok());
        Sound {
            speaker: output.map(|output| Player::start(output, threads.clone())),
            level,
            forced,
            voice: None,
            choice,
        }
    }

    /// Frees what the loudspeaker has played.
    pub(crate) fn tick(&mut self) {
        if let Some(speaker) = &mut self.speaker {
            speaker.tidy();
        }
    }

    /// A voice is chosen on the screen: the preferences' from now on.
    pub(crate) fn voice_chosen(&mut self) {
        self.choice = VoiceChoice::Preferred;
    }

    /// The level and the voice of the preferences. The voice's index is read here, its pages'
    /// positions on the loudspeaker's thread, which then reads its clips from the card as it says
    /// them.
    pub(crate) fn follow(&mut self, prefs: &Preferences, files: &FolderFiles) {
        self.level = self.forced.unwrap_or(sound_level(prefs.sound));
        let wanted = match &self.choice {
            VoiceChoice::Preferred => prefs.voice.clone(),
            VoiceChoice::Forced(voice) => voice.clone(),
        };
        let Some(speaker) = self.speaker.as_mut().filter(|_| wanted != self.voice) else {
            return;
        };
        let opened = match wanted.as_deref().map(|name| open_voice(files, name)) {
            Some(Ok(open)) => speaker.open_voice(open).map(|()| true),
            Some(Err(e)) => {
                warn!("no voice {}: {e}", wanted.as_deref().unwrap_or_default());
                speaker.set_voice(None).map(|()| false)
            }
            None => speaker.set_voice(None).map(|()| false),
        };
        self.voice = match opened {
            Ok(found) => wanted.filter(|_| found),
            Err(e) => {
                warn!("no voice: {e}");
                None
            }
        };
        if let Some(name) = &self.voice {
            info!("voice: {name}");
        }
    }

    /// Plays the announcement's cue, then says a move or the end; the player's own moves too with
    /// `speak`.
    pub(super) fn announce(&mut self, announcement: &Announcement, speak: MoveVoice) {
        if let Some(cue) = cue_for(announcement, self.level) {
            self.play(cue);
        }
        if self.level == Level::Off {
            return;
        }
        let ids = match announcement {
            Announcement::EngineMove(played) if matches!(speak, MoveVoice::Speaker(_)) => {
                voice::move_clips(&played.before, played.m)
            }
            Announcement::Moved(played)
                if !played.by_engine && matches!(speak, MoveVoice::Speaker(Speak::Both)) =>
            {
                voice::move_clips(&played.before, played.m)
            }
            Announcement::GameOver(end) => voice::end_clips(*end),
            _ => return,
        };
        self.speak(ids);
    }

    /// Says clips with the voice, after what is queued: the loudspeaker's voice thread decodes
    /// them, the application does not wait.
    pub(crate) fn speak(&mut self, ids: Vec<String>) {
        if self.level == Level::Off {
            return;
        }
        if let (Some(_), Some(speaker)) = (&self.voice, &mut self.speaker) {
            speaker.say(ids);
        }
    }

    /// Silence, at once: the player is about to speak.
    pub(crate) fn hush(&mut self) {
        if let Some(speaker) = &mut self.speaker {
            speaker.hush();
        }
    }

    /// Plays a cue at once over what the voice says, else after what is queued.
    pub(crate) fn play(&mut self, cue: Cue) {
        if self.level != Level::Off
            && let Some(speaker) = &mut self.speaker
        {
            speaker.cue(cue);
        }
    }
}

/// The voices of the card's `voices/`, as their indexes describe them.
pub(crate) fn card_voices(files: &FolderFiles) -> voice::Voices {
    let names = files.list(voice::DIR).unwrap_or_else(|e| {
        warn!("{}: {e}", voice::DIR);
        Vec::new()
    });
    let packs = names
        .into_iter()
        .filter_map(|file| file.strip_suffix(".opus").map(str::to_string))
        .filter_map(|name| {
            let (_, index) = voice::paths(&name);
            let about = files
                .read(&index)
                .map_err(voice::Error::from)
                .and_then(|text| voice::About::read(&String::from_utf8_lossy(&text)));
            match about {
                Ok(about) => Some((name, about)),
                Err(e) => {
                    warn!("voice {name}: {e}");
                    None
                }
            }
        })
        .collect();
    voice::Voices::new(packs)
}

/// A voice of the card's `voices/`, by its pack's name: its index read and its sound's file
/// opened, and what is left to do to say with it, some hundreds of small reads.
pub fn open_voice(
    files: &FolderFiles,
    pack: &str,
) -> std::io::Result<impl FnOnce() -> Result<Voice, voice::Error> + Send + 'static> {
    let (sound, json) = voice::paths(pack);
    let index = String::from_utf8_lossy(&files.read(&json)?).into_owned();
    // Its pages' headers are read one by one, some 3 KB apart, and a seek empties the buffer: with
    // the usual 8 KB, that read 2.3 MB of a voice of 0.8 MB. The clips are read a page at a time,
    // past the buffer.
    let source = files.open_with(512, &sound)?;
    Ok(move || voice::Pack::open(source, &index))
}

fn sound_level(level: SoundLevel) -> Level {
    match level {
        SoundLevel::Off => Level::Off,
        SoundLevel::Essential => Level::Essential,
        SoundLevel::All => Level::All,
    }
}
