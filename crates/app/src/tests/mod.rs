mod engines;
mod games;
mod screens;
mod sound;
mod support;
mod tutor;
mod updates;
mod vintage;
mod web;
mod web_study;
mod web_updates;

use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::preferences::{self, Opponent, Preferences};
use femtochess_core::reader::{BoardEvent, BoardRequest};
use femtochess_core::session::{Effect, Phase, Session, Settings};
use femtochess_core::shakmaty::{Board, Chess, Color, Position, Square};
use femtochess_engines::Engine;
use femtochess_engines::worker::EngineWorker;
use femtochess_platform::{
    AudioSource, Capabilities, Connection, Found, HttpRequest, HttpResponse, Secrets, Store,
    Threads, TimeSource, WallClock, WifiFailure, WifiNetwork,
};

use super::engines::{engine_limits, rom_programs};
use super::*;
use femtochess_wifi::service::State as WifiState;
