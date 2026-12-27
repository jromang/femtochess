//! Writes the fuzzer's first inputs, `fuzz/seeds/<target>/`, from the crates' own writers and from
//! texts made up here: whole files, so that the fuzzer starts beyond the magic numbers; those made up
//! by hand are read first. Run it after changing a format:
//!
//! ```sh
//! cd fuzz && cargo run --example seeds
//! ```

use std::io::{Cursor, Write};
use std::path::Path;

use femtochess_core::estimate::{self, Estimate};
use femtochess_core::interrupted::Interrupted;
use femtochess_core::preferences::Preferences;
use femtochess_core::repertoire::Tree;
use femtochess_core::{puzzle, repertoire};
use femtochess_eboard_proto::codec::{Decoder, Message};
use femtochess_eboard_proto::{BoardEmulator, chesslink};
use femtochess_maia3::{Int8, Model};
use femtochess_otree::Builder as TreeBuilder;
use femtochess_puzzles::Builder as PuzzleBuilder;
use femtochess_romset as rom;
use femtochess_sdpack::CardRecord;
use femtochess_test_support::maia_weights;
use femtochess_update::image;
use opus_pure::{Application, OggOpusWriter, OpusEncoder, OpusHead};
use sha2::{Digest, Sha256};
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Move, Position};

type Failure = Box<dyn std::error::Error>;
/// A target's first inputs, by name.
type Inputs = Vec<(&'static str, Vec<u8>)>;

fn main() -> Result<(), Failure> {
    let seeds: [(&str, Inputs); 18] = [
        ("opening_tree", vec![("tree", opening_tree()?)]),
        ("puzzles", vec![("puzzles", puzzles()?)]),
        ("polyglot_book", vec![("book", book()?)]),
        ("maia_weights", maia()?),
        ("rom_archive", archives()?),
        ("pack_manifest", manifests()?),
        ("firmware_image", vec![("image", firmware()?)]),
        ("pgn", vec![("games", GAMES.into())]),
        ("card_records", records()?),
        ("eboards", eboards()),
        ("web_api", texts(&WEB_API)),
        ("setup_requests", setup()),
        ("request_head", heads()),
        ("lichess_stream", texts(&LICHESS)),
        ("engine_lines", texts(&ENGINE)),
        ("voice_network", vec![("two_words", network())]),
        ("voice_pack", vec![("voice", voice()?)]),
        ("voice_recording", vec![("tone", recording())]),
    ];
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("seeds");
    for (target, files) in seeds {
        let folder = folder.join(target);
        std::fs::create_dir_all(&folder)?;
        for (name, bytes) in files {
            std::fs::write(folder.join(name), bytes)?;
        }
    }
    Ok(())
}

fn texts(texts: &[(&'static str, &str)]) -> Inputs {
    let bytes = |&(name, text): &(&'static str, &str)| (name, text.into());
    texts.iter().map(bytes).collect()
}

fn played(moves: &str) -> Result<Vec<Move>, Failure> {
    let mut position = Chess::default();
    let mut played = Vec::new();
    for uci in moves.split_whitespace() {
        let m = uci.parse::<UciMove>()?.to_move(&position)?;
        position.play_unchecked(m);
        played.push(m);
    }
    Ok(played)
}

fn opening_tree() -> Result<Vec<u8>, Failure> {
    let mut builder = TreeBuilder::new(4, 1000);
    for (moves, white, black) in [
        ("e2e4 e7e5 g1f3 b8c6", 1500, 1450),
        ("e2e4 c7c5", 900, 2100),
        ("d2d4 d7d5", 2600, 2600),
    ] {
        builder.add_game(&played(moves)?, white, black, None);
    }
    let mut file = Vec::new();
    builder.write(&mut file, 1, "seeds")?;
    Ok(file)
}

fn puzzles() -> Result<Vec<u8>, Failure> {
    let mut builder = PuzzleBuilder::new();
    // Made up: a mate in one, en passant, a promotion, castling on both sides.
    for (id, fen, moves, rating, themes) in [
        (
            "mate1",
            "6k1/5ppp/8/8/8/8/5PPP/3RR1K1 b - - 0 1",
            "g8f8 e1e8",
            900,
            1,
        ),
        (
            "epepe",
            "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 2",
            "e5d6 e8d7",
            1000,
            2,
        ),
        (
            "queen",
            "8/P6k/8/8/8/8/8/K7 b - - 0 1",
            "h7h6 a7a8q",
            1490,
            4,
        ),
        (
            "castl",
            "r3k2r/ppp1qppp/8/3pP3/8/8/PPP2PPP/R3K2R w KQkq d6 0 12",
            "e1g1 e8c8",
            1500,
            8,
        ),
    ] {
        builder.add(id, fen, moves, rating, themes).ok_or(id)?;
    }
    let mut file = Vec::new();
    builder.write("seeds", &mut file)?;
    Ok(file)
}

fn book() -> Result<Vec<u8>, Failure> {
    use femtochess_engines::polyglot::Entry;
    use femtochess_polyglot::{encode, key};
    let mut position = Chess::default();
    let mut entries = Vec::new();
    for m in played("e2e4 e7e5 g1f3")? {
        for (m, weight) in [(m, 3), (position.legal_moves()[0], 1)] {
            entries.push(Entry {
                key: key(&position),
                raw_move: encode(m),
                weight,
                learn: 0,
            });
        }
        position.play_unchecked(m);
    }
    entries.sort_by_key(|e| e.key);
    Ok(entries.iter().flat_map(|e| e.to_bytes()).collect())
}

fn maia() -> Result<Inputs, Failure> {
    let weights = maia_weights(&[]);
    let model = Model::read_quantized(&mut Cursor::new(&weights), Int8::ALL)?;
    let mut int8 = Vec::new();
    model.write_safetensors(&mut int8)?;
    Ok(vec![("f32", weights), ("int8", int8)])
}

/// The program that the target looks for, stored, deflated, and in an archive of archives.
fn archives() -> Result<Inputs, Failure> {
    let program: [u8; 16] = std::array::from_fn(|n| n as u8);
    let mut deflated = vec![0b0000_0001, 16, 0, !16, !0];
    deflated.extend(program);
    let stored = zip("fake.bin", 0, &program, &program);
    let deflated = zip("fake.bin", 8, &program, &deflated);
    let nested = zip("fake.zip", 0, &deflated, &deflated);
    let crc = rom::crc32(&program);
    for archive in [&stored, &deflated] {
        rom::from_zip(archive, crc).ok_or("an archive")?;
    }
    rom::from_zip(&nested, rom::crc32(&deflated)).ok_or("an archive")?;
    Ok(vec![
        ("stored", stored),
        ("deflated", deflated),
        ("nested", nested),
    ])
}

/// An archive of one file, `packed` as `method` says.
fn zip(name: &str, method: u16, file: &[u8], packed: &[u8]) -> Vec<u8> {
    let mut shared = Vec::new();
    shared.extend([20, 0, 0, 0]);
    shared.extend(method.to_le_bytes());
    shared.extend([0; 4]);
    shared.extend(rom::crc32(file).to_le_bytes());
    shared.extend((packed.len() as u32).to_le_bytes());
    shared.extend((file.len() as u32).to_le_bytes());
    shared.extend((name.len() as u16).to_le_bytes());
    shared.extend([0; 2]);
    let mut zip = b"PK\x03\x04".to_vec();
    zip.extend(&shared);
    zip.extend(name.as_bytes());
    zip.extend(packed);
    let directory = zip.len();
    zip.extend(b"PK\x01\x02\x14\x00");
    zip.extend(&shared);
    zip.extend([0; 14]);
    zip.extend(name.as_bytes());
    let length = zip.len() - directory;
    zip.extend(b"PK\x05\x06\0\0\0\0\x01\0\x01\0");
    zip.extend((length as u32).to_le_bytes());
    zip.extend((directory as u32).to_le_bytes());
    zip.extend([0; 2]);
    zip
}

fn manifests() -> Result<Inputs, Failure> {
    let sum = "1".repeat(64);
    let release = format!(
        r#"{{"schema":2,"release":"0.3.0-rc.1+g1","firmware":{{"board":"corep4x","version":"0.3.0","url":"https://a.org/f.bin","size":10,"sha256":"{sum}"}},"items":[{{"id":"openings","title":"Names","detail":"ECO","default":true,"files":[{{"path":"books/openings.tsv","join":"tsv","parts":["https://a.org/a","https://a.org/b"],"size":3,"sha256":"{sum}"}}]}}],"installed":["openings"]}}"#
    );
    let first = format!(
        r#"{{"version":1,"items":[{{"id":"gaia","title":"Gaia","files":[{{"path":"engines/gaia/g.bin","url":"http://a.org/g","size":1,"sha256":"{sum}"}}]}}]}}"#
    );
    CardRecord::parse(release.as_bytes())?;
    CardRecord::parse(first.as_bytes())?;
    Ok(vec![("schema2", release.into()), ("schema1", first.into())])
}

/// An image of two segments that says nothing: a header, a description's magic word, zeros.
fn firmware() -> Result<Vec<u8>, Failure> {
    let mut image = vec![0; 24];
    image[0] = 0xE9;
    image[1] = 2;
    image[12] = 0x12;
    image[23] = 1;
    for (length, start) in [(32u32, 0xABCD_5432u32), (8, 0)] {
        image.extend([0; 4]);
        image.extend(length.to_le_bytes());
        image.extend(start.to_le_bytes());
        image.resize(image.len() + length as usize - 4, 0);
    }
    image.resize((image.len() + 1).next_multiple_of(16), 0);
    let digest = Sha256::digest(&image);
    image.extend(digest);
    image::check(&image)?;
    Ok(image)
}

const GAMES: &str = "[Event \"A game\"]\n[White \"A\"]\n[Black \"B\"]\n[WhiteElo \"1500\"]\n\
[Result \"1-0\"]\n[Orientation \"white\"]\n\n1. e4 { Best [%clk 0:05:00] by test } e5 2. Nf3 $1 Nc6 \
( 2... d6 3. d4 ( 3. Bc4 ) ) 3. Bb5 a6 ; a rest of line\n4. O-O 1-0\n\n% a line passed over\n\
[Event \"An endgame\"]\n[FEN \"4k3/8/8/8/8/8/4P3/4K3 w - - 0 1\"]\n\n1. e4 Kd7 2. e5 *\n";

/// What the device keeps, as it writes it, each after the digit that the target takes for it; then
/// the card's lists.
fn records() -> Result<Inputs, Failure> {
    let mut estimate = Estimate::default();
    estimate.count(&estimate::Result {
        opponent: "Maia 1500".into(),
        rating: 1500,
        deviation: 80.0,
        score: 1.0,
    });
    let mut puzzles = puzzle::Progress::new(1500);
    puzzles.score("00008", 1600, true);
    puzzles.score("0000D", 1400, false);
    puzzles.theme = Some("fork".into());
    let tree = Tree::read(GAMES.as_bytes())?;
    let mut repertoires = repertoire::Progress::default();
    let lines = repertoires.opened("a.pgn", &tree);
    repertoires.source = Some(repertoire::Source::File("a.pgn".into()));
    repertoires.score("a.pgn", *lines.first().ok_or("a line")?, true, &lines);
    let interrupted = "version = 1\nstart = \"rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1\"\n\
        moves = \"e2e4 e7e5\"\nhuman = \"white\"\nbottom = \"white\"\ncadence = \"40/90/30+30\"\n\
        mode = \"normal\"\nwhite_ms = 900000\nwhite_moves = 1\nblack_ms = 890000\nblack_moves = 1\n\
        engine_move = \"g1f3\"\n";
    let interrupted = Interrupted::parse(interrupted)?;
    let openings = "eco\tname\tpgn\nC20\tKing's Pawn Game\t1. e4 e5\nA00\tNone\t1. e4 e4\n";
    let books = "; books\n[a.bin]\nsmall = a_b\nlarge = A book\n[b.bin]\n";
    Ok([
        ("settings", Preferences::default().to_toml()),
        ("rating", estimate.to_toml()),
        ("puzzles", puzzles.to_toml()),
        ("repertoires", repertoires.to_toml()),
        ("interrupted", interrupted.to_text()),
        ("openings", openings.into()),
        ("books", books.into()),
    ]
    .into_iter()
    .enumerate()
    .map(|(which, (name, text))| (name, format!("{which}{text}").into_bytes()))
    .collect())
}

const WEB: [(&str, &str); 2] = [
    (
        "get",
        "GET /api/v1/state HTTP/1.1\r\nHost: 192.168.1.2:8647\r\nAuthorization: Bearer 0123\r\n\r\n",
    ),
    (
        "post",
        "POST /api/v1/games HTTP/1.1\r\nHost: a\r\nOrigin: http://a\r\nX-Name: a.pgn\r\nContent-Length: 4\r\n\r\nbody",
    ),
];

/// What a request says: its address, then its body.
const WEB_API: [(&str, &str); 4] = [
    (
        "question",
        r#"offset=64
{"updates":{"page":0,"language":"fr"}}"#,
    ),
    (
        "explore",
        r#"folder=games&name=a.pgn
{"game":{"id":7,"ply":2,"fen":"rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"},"command":{"explore":{"trial":null,"fen":"rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1","compare":{"elo":1600,"band":true},"confirmed":{"paused":false}}}}"#,
    ),
    (
        "profile",
        r#"as=replacement&name=%C3%89cossaise.pgn&original=ab
{"game":{"id":7,"ply":2,"fen":"rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"},"command":{"saveProfile":{"revision":1,"name":"Rapide [B90]","replaces":null,"profile":{"engine":"HumanLike","color":"Random","elo":1500,"vintage":"microchess","level":1,"module":"auto","clock":"5+3","voicePack":"","bookFile":"","tutor":"off"}}}}"#,
    ),
    (
        "training",
        r#"as=import&name=study
{"game":{"id":7,"ply":2,"fen":"rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"},"name":"study.pgn","digest":"0000000000000000000000000000000000000000000000000000000000000000","side":"white","confirmed":{"paused":true}}"#,
    ),
];

const LICHESS: [(&str, &str); 3] = [
    (
        "events",
        r#"{"type":"gameStart","game":{"gameId":"a","color":"white","speed":"blitz","rated":true,"compat":{"board":true}}}

{"type":"challenge","challenge":{"id":"b","challenger":{"name":"A","id":"a","rating":737},"destUser":{"name":"Me","id":"me"},"variant":{"key":"standard"},"speed":"rapid","timeControl":{"type":"clock","limit":600,"increment":5},"color":"random"}}
"#,
    ),
    (
        "game",
        r#"{"type":"gameFull","id":"a","speed":"blitz","white":{"id":"a","name":"A","rating":716},"black":{"aiLevel":2},"initialFen":"startpos","clock":{"initial":300000,"increment":0},"state":{"type":"gameState","moves":"","wtime":300000,"btime":300000,"status":"started"}}
{"type":"gameState","moves":"e2e4 e7e5","wtime":299000,"btime":300000,"winc":0,"binc":0,"status":"resign","winner":"black","bdraw":true}
{"type":"opponentGone","gone":true,"claimWinInSeconds":8}
"#,
    ),
    (
        "analysis",
        r#"{"depth":60,"pvs":[{"moves":"e7e5 g1f3","cp":22},{"moves":"c7c6","mate":-3}]}
{"dtz":-2,"category":"loss","moves":[{"uci":"d1d2","dtz":1,"category":"win"}]}
{"white":10,"draws":5,"black":5,"moves":[{"uci":"e7e5","san":"e5","white":6,"draws":2,"black":2}]}
{"id":"me","username":"Me","perfs":{"rapid":{"games":120,"rating":1720,"prov":true}}}
"#,
    ),
];

const ENGINE: [(&str, &str); 2] = [
    (
        "search",
        "info depth 12 multipv 2 score cp -31 nodes 1000 pv e2e4 e7e5 g1f3\ninfo depth 13 multipv 1 score mate 3 pv d2d4\r\ninfo string pv e2e4\nbestmove e2e4 ponder e7e5\n",
    ),
    (
        "commands",
        "position startpos moves e2e4 e7e5\nposition fen 4k3/8/8/8/8/8/4P3/4K3 w - - 0 1 moves e2e4\ngo wtime 60000 btime 50000 winc 2000 binc 2000 movestogo 20 depth 3 nodes 4 movetime 5 infinite\n",
    ),
];

/// A board's first byte, then what it sent in pieces of at most 255 bytes.
fn sent(which: u8, pieces: &[&[u8]]) -> Vec<u8> {
    let mut data = vec![which];
    for piece in pieces {
        for piece in piece.chunks(255) {
            data.push(piece.len() as u8);
            data.extend(piece);
        }
    }
    data
}

fn eboards() -> Inputs {
    let mut board = BoardEmulator::new();
    board.receive(b"BGMD");
    let usb = board.take_output();
    let dump = Decoder::new().feed(&usb).iter().map(Message::encode).next();
    // The starting position as each board tells it.
    let ids: Vec<String> = (0..320)
        .map(|n| ((n / 5 + 1) * 3 % 250).to_string())
        .collect();
    let certabo = format!(":{}\r\n", ids.join(" "));
    let status =
        chesslink::encode("srnbqkbnrpppppppp................................PPPPPPPPRNBQKBNR");
    let mut chessnut = vec![0x01, 0x24];
    chessnut.extend([0x58, 0x23, 0x31, 0x85, 0x44, 0x44, 0x44, 0x44]);
    chessnut.extend([0; 16]);
    chessnut.extend([0x77, 0x77, 0x77, 0x77, 0xA6, 0xC9, 0x9B, 0x6A]);
    chessnut.extend([0; 4]);
    let hid = [
        0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x43, 0x95, 0x20, 0x91, 0x02, 0xC0,
    ];
    vec![
        ("usb", sent(b'0', &[&dump.unwrap_or_default(), &usb])),
        (
            "certabo",
            sent(b'1', &[certabo.as_bytes(), certabo.as_bytes()]),
        ),
        ("bauerino", sent(b'2', &[b":255 255 0 0 0 0 255 255\r\n"])),
        (
            "chesslink",
            sent(b'3', &[&chesslink::encode("v0110"), &status]),
        ),
        (
            "chessnut",
            sent(b'4', &[&chessnut, &[0x2A, 0x02, 80, 1], &[0x32, 0x01, 0]]),
        ),
        (
            "saitek",
            sent(
                b'5',
                &[
                    b"\r\n- Saitek OSA (Analyst)\r\n>\x17",
                    b"  1. e2-e4   00:00  \x17 c7-c5\r\n>\x17",
                ],
            ),
        ),
        ("chessnut-usb", sent(b'6', &[&hid, &chessnut])),
        (
            "pegasus",
            sent(
                b'7',
                &[b"cABCD", b"BEGHIMU", &[96, 7, 5, 3, 0, 1, 12, 28, 0]],
            ),
        ),
    ]
}

/// The requests of [`WEB`], the second read from the fortieth byte on.
fn heads() -> Inputs {
    let cut = |(name, text): (&'static str, &str)| (name, format!("({text}").into_bytes());
    WEB.map(cut).into()
}

fn setup() -> Inputs {
    let mut improv = b"3IMPROV\x01\x03\x0a\x01\x08\x03net\x03key".to_vec();
    // The packet's length is what follows it.
    improv[9] = (improv.len() - 10) as u8;
    let sum = improv[1..].iter().fold(0u8, |sum, b| sum.wrapping_add(*b));
    improv.extend([sum, b'\n']);
    vec![
        (
            "portal",
            b"0POST /join HTTP/1.1\r\nHost: 192.168.4.1\r\nAccept-Language: fr-FR,en;q=0.5\r\nContent-Length: 24\r\n\r\nssid=a%20b&password=c+d%".into(),
        ),
        (
            "signin",
            b"1GET /callback?code=a%2Fb&state=c HTTP/1.1\r\nAccept-Language: de\r\n\r\n".into(),
        ),
        (
            "dns",
            b"2\xab\xcd\x01\0\0\x01\0\0\0\0\0\0\x07captive\x05apple\x03com\0\0\x01\0\x01".into(),
        ),
        ("improv", improv),
    ]
}

/// A tenth of a second of a tone, as the recorder keeps a line.
fn recording() -> Vec<u8> {
    let tone: Vec<f32> = (0..1600).map(|n| 0.3 * (n as f32 * 0.1).sin()).collect();
    femtochess_voice_recorder::sound::flac(&tone)
}

fn network() -> Vec<u8> {
    let words = ["king", "queen"].map(str::to_string);
    femtochess_test_support::Speech::new("en", words).network()
}

/// A quarter of a second of a tone, as two clips.
fn voice() -> Result<Vec<u8>, Failure> {
    let rate = 24_000;
    let frame = rate / 50;
    let mut encoder = OpusEncoder::new(rate as i32, 1, Application::Audio)?;
    encoder.bitrate_bps = 16_000;
    let head = OpusHead::for_encoder(&encoder, rate as u32);
    let mut writer = OggOpusWriter::new(Vec::new(), head)?;
    writer.set_page_target(100);
    let mut packet = vec![0u8; opus_pure::MAX_PACKET_BYTES];
    for block in 0..12 {
        let tone: Vec<f32> = (0..frame)
            .map(|n| 0.3 * ((block * frame + n) as f32 * 0.1).sin())
            .collect();
        let length = encoder.encode(&tone, frame, &mut packet)?;
        writer.write_packet(&packet[..length])?;
    }
    let sound = writer.finish()?;
    let index = r#"{"version":1,"language":"xx","voice":"m","clips":{"a":[0,60],"b":[120,200]}}"#;
    let mut file = Vec::new();
    file.write_all(&(index.len() as u16).to_le_bytes())?;
    file.write_all(index.as_bytes())?;
    file.write_all(&sound)?;
    Ok(file)
}
