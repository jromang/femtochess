// What the board and the page say to each other. Generated from crates/web/src/api by the crate's
// tests, which say how when it is stale. Do not edit.

/**
 * What the board is asked whatever the game, and changes nothing.
 */
export type Question = "panel" | "romImport" | { "diagnostics": { before: number | null, } } | "progress" | { "isLegal": { fen: string, } } | { "levels": { program: string, } } | { "programs": { offset: number, } } | { "updates": { page: number, language: string, } };

export type PanelInput = { "down": number } | "up" | { "level": number } | "reset" | "close";

export type PanelState = { ticket: number, display: PanelDisplay, keys: Array<string>, levels: number | null, held: number | null, speed: string, };

export type PanelDisplay = "starting" | "failed" | { "digits": [number, number, number, number] } | { "lines": [string, string] };

export type Calibration = "certabo";

export type Broadcast = "available" | "confirm" | "starting" | { "live": string } | "failed";

export type EngineSearch = { "state": "queued" } | { "state": "searching" } | { "state": "unavailable" } | { "state": "complete", depth: number, elapsedMs: number, lines: Array<EngineLine>, };

export type EngineResult = { computer: Choice, search: EngineSearch, };

/**
 * A command, and the game it is for.
 */
export type CommandRequest = { game: Anchor, command: Command, };

/**
 * One full move includes White and Black. A null limit leaves the book unrestricted.
 */
export type BookOptions = { bookSelection: 'weighted' | 'highest', bookMinimum: number, bookMoves: number | null, };

/**
 * The game that a command is for. The board refuses it once the game has gone on.
 */
export type Anchor = { id: number, ply: number, fen: string, };

/**
 * The player agreed to pause or replace the game, which they saw running or paused.
 */
export type Confirmation = { paused: boolean, };

/**
 * The rating at which the moves of a position are compared.
 */
export type Comparison = { elo: number,
/**
 * Whether the games counted are only those of players near this rating.
 */
band: boolean, };

/**
 * What the player does from the page.
 */
export type Command = "openPanel" | { "panel": { ticket: number, input: PanelInput, } } | { "importRoms": { url: string, } } | "cancelRomImport" | { "invite": { white: boolean, } } | "endInvitation" | { "shareDiagram": Lesson } | "stopDiagram" | { "selectPlayer": { current: string, key: string, } } | { "addPlayer": { current: string, name: string, } } | { "renamePlayer": { current: string, name: string, } } | "authoriseBroadcast" | { "prepareBroadcast": { title: string, round: string, delaySeconds: number, } } | "stopBroadcast" | "useKeyboard" | "useBoard" | "takeSpeech" | "returnSpeech" | { "enterMove": { notation: string, } } | "undo" | "switchSides" | "moveNow" | "pause" | "resume" | { "practice": { confirmed: Confirmation, } } | { "start": { profile: Profile, } } | { "play": { fen: string, moves: string, confirmed: Confirmation, } } | { "analyse": { fen: string, moves: string, confirmed: Confirmation, } } | { "saveProfile": { revision: number, name: string,
/**
 * The profile it takes the place of.
 */
replaces: string | null, profile: Profile, } } | { "deleteProfile": { revision: number, name: string, } } | { "setLanguage": { language: string, } } | { "setTimeZone": { zone: string, } } | { "setTutor": { tutor: Tutor, } } | { "setSound": { sound: Sound, } } | { "setVoice": { voice: string | null, } } | { "setTalk": { talk: Talk, } } | { "setBook": { book: string, } } | { "setBookPlay": { book: string, play: BookOptions, } } | "tryVoice" | "toggleHumanTime" | "nextVintageSpeed" | "nextScreenOff" | "nextClockAtRest" | { "toggleFavourite": { program: string, } } | "flashLights" | "openWifi" | "openLichess" | "openComputers" | { "forgetNetwork": { ssid: string, } } | { "signOut": { account: string, } } | { "useComputer": { id: string | null, } } | { "forgetComputer": { id: string, } } | { "openUpdates": { revision: number, } } | { "checkUpdates": { revision: number, } } | { "verifyItem": { revision: number, id: string, } } | { "downloadUpdate": { revision: number, } } | { "cancelUpdate": { revision: number, } } | { "chooseOffer": { revision: number, offer: number, selected: boolean, } } | { "vintageTurn": VintageTurn } | { "vintageStatus": { ticket: number, } } | { "explore": { trial: number | null, fen: string,
/**
 * Moves from the root diagram, in UCI.
 */
moves: string,
/**
 * Additional paired computers explicitly chosen for this trial.
 */
computers: Array<string>, compare: Comparison | null, confirmed: Confirmation, } } | { "exploreStatus": { trial: number, } } | { "review": { trial: number | null, fen: string, } } | { "reviewStatus": { trial: number, } } | { "endTrial": { trial: number, } };

/**
 * Trains a repertoire of the card on the board.
 */
export type Training = { game: Anchor, name: string,
/**
 * The file's SHA-256, in hexadecimal: the version that the player sees.
 */
digest: string, side: TrainedSide, confirmed: Confirmation, };

/**
 * The side whose moves are trained.
 */
export type TrainedSide = "white" | "black";

export type Subsystem = "firmware" | "application" | "board" | "audio" | "engine" | "vintage" | "network" | "storage" | "update" | "web" | "simulator";

export type Severity = "error" | "warning" | "info";

/**
 * A source location identifies the message in the build without storing its arguments.
 */
export type Diagnostic = { "site": { subsystem: Subsystem, severity: Severity, line: number, } } | { "memory": { internal: number, dma: number, psram: number, } };

export type LogEntry = { seconds: number, event: Diagnostic, };

export type LogPage = { entries: Array<LogEntry>, warnings: Array<LogEntry>, before: number | null, dropped: number, };

/**
 * The answer to a [`Question`] or a [`Command`], under the name of what was asked, so that the
 * page's types find it. A command that is not here answers nothing.
 */
export type Answer = { "panel": PanelState | null } | { "romImport": RomImport } | { "vintageTurn": number } | { "vintageStatus": VintageReply | null } | { "diagnostics": LogPage } | { "isLegal": boolean } | { "levels": Array<string> } | { "programs": Array<Program> } | { "progress": Progress } | { "updates": Updates } | { "explore": number } | { "exploreStatus": Exploration } | { "review": number } | { "reviewStatus": Verdict | null };

/**
 * The body of a refusal.
 */
export type ErrorBody = { code: WebError, };

/**
 * Only the pair measured together, independent of the installed ROMs.
 */
export type VintageMachine = "microchess" | "turochamp";

export type VintageTurn = { machine: VintageMachine, fen: string, moves: string,
/**
 * How much of the line was supplied before the machines took over.
 */
openingPlies: number, };

export type VintageReply = {
/**
 * A legal UCI move or a resignation. Search failures have their own error.
 */
best: string | null, elapsedMs: number, };

/**
 * Why a request is refused. The page has a message for each (`assets/errors.js`).
 */
export type WebError = "accessEnded" | "wrongPin" | "notUnderstood" | "noAnswer" | "onlineGame" | "invalidBroadcast" | "phoneInUse" | "interruptedGame" | "staleGame" | "gamePaused" | "gameInProgress" | "notNow" | "boardBusy" | "boardDisconnected" | "boardMismatch" | "illegalMove" | "notAvailable" | "notOffered" | "missingPart" | "noEngine" | "staleUpdate" | "invalidPosition" | "invalidMoves" | "invalidMark" | "gameOver" | "staleTrial" | "vintageFailure" | "staleProfiles" | "stalePlayer" | "invalidPlayerName" | "tooManyPlayers" | "temporaryGuest" | "invalidProfileName" | "nameTaken" | "tooManyProfiles" | "noCard" | "cardFailed" | "transferFailed" | "fileNotFound" | "fileExists" | "fileChanged" | "fileTooLarge" | "invalidFileName" | "invalidGames" | "invalidRepertoire" | "invalidRecord" | "invalidRom" | "invalidRomLink" | "downloadFailed";

/**
 * The player's files: a collection, never a path.
 */
export type Folder = "games" | "repertoires";

/**
 * Where a list of files starts.
 */
export type Page = { offset: number, };

/**
 * A file to read.
 */
export type Read = { folder: Folder, name: string, };

/**
 * What a file sent becomes.
 */
export type Upload = { "as": "import", name: string, } | { "as": "copy", name: string, } | { "as": "replacement", name: string, original: string, };

/**
 * The file that an upload made.
 */
export type Uploaded = { name: string, games: number, };

/**
 * What a backup takes beside the player's files.
 */
export type Personal = { kind: PersonalKind, };

export type PersonalKind = "config" | "roms";

/**
 * A record of the player's, by its file's name.
 */
export type Record = { name: string, };

/**
 * A machine's ROMs, by the name of their set.
 */
export type Rom = { set: string, };

export type RomImport = "idle" | { "downloading": number } | { "scanning": { entries: number, chips: number, } } | { "installing": { done: number, total: number, } } | { "finished": { installed: Array<string>, existing: Array<string>, } } | "cancelled" | { "failed": WebError };

export type Permission = "live" | "library" | "progress" | "catalogue";

export type ReaderChange = { "grant": Permission } | { "revoke": Permission };

export type Access = { version: number, permission: Permission, pageSize: number | null, };

/**
 * The key that a browser gives with each request.
 */
export type Key = { token: string, };

/**
 * The game, as the live socket sends it and `GET state` answers it. A program may follow it with
 * a spectator's link: the fields that a spectator reads keep their names and meanings. The
 * others are left out for a spectator.
 */
export type State = { theme: string, id: number, ply: number, fen: string,
/**
 * Milliseconds left, White's then Black's.
 */
clock: [number, number],
/**
 * Whose clock runs.
 */
running: Side | null, timed: boolean, phase: Phase, paused: boolean, opening: string | null,
/**
 * The last move, in SAN.
 */
last: string | null, opponent: string,
/**
 * The player's side.
 */
human: Side, online: boolean, guest: boolean, lesson?: Lesson,
/**
 * Omitted for spectators and for activities that do not accept local moves.
 */
keyboard?: boolean,
/**
 * Whose input the invitation accepts. Omitted from games without an invited player.
 */
invited?: boolean, broadcast?: Broadcast, panel?: boolean,
/**
 * Local library and revision, visible to the paired browser only.
 */
player?: string, playerName?: string,
/**
 * As in a PGN: `*` while the game lasts.
 */
result: string,
/**
 * The squares of the last move: from, which a dropped piece does not have, and to.
 */
highlight?: [string | null, string], switchSides?: boolean, moveNow?: boolean, connected?: boolean, calibration?: Calibration,
/**
 * The placement that the board reads, when it recognises the pieces.
 */
actual?: string,
/**
 * 64 digits from a8 to h1, when the board only tells which squares are taken.
 */
occupied?: string,
/**
 * The placement that the board should show.
 */
expected?: string,
/**
 * The engine's move that the player has yet to play on the board, in SAN.
 */
pending?: string,
/**
 * The engine's lines. None during an online game.
 */
lines?: Array<string>, reviewReady?: boolean, practiceReady?: boolean, };

/**
 * One lesson position. The score sheet and the solution stay in the teacher's browser.
 */
export type Lesson = { fen: string, marks: Array<string>, };

/**
 * A side, as its place in the lists: White is 0.
 */
export type Side = 0 | 1;

/**
 * Where the game stands.
 */
export type Phase = "waiting" | "turn" | "thinking" | "move" | "end";

/**
 * The device: what it has, and how it is set.
 */
export type Settings = { battery: string | null, version: string,
/**
 * Where the page is served.
 */
network: string | null,
/**
 * Whether the board's LEDs may be tried now.
 */
lights: boolean, wifi: boolean, lichess: boolean,
/**
 * Whether it may use a computer's engine.
 */
computers: boolean, networks: Array<string> | null, account: string | null, bridges: Array<Choice>, computer: string | null, audio: boolean, card: boolean,
/**
 * Bytes free on the card.
 */
free: number | null, language: string, zone: string, zones: Array<string>,
/**
 * Minutes before the clock shows on a board at rest, and before the screen goes off.
 */
clockAtRest: number | null, screenOff: number | null, sound: Sound, talk: Talk, voice: string | null, voices: Array<Choice>,
/**
 * Whether the human-like opponent takes a player's time to think.
 */
humanTime: boolean,
/**
 * How a vintage machine's time goes.
 */
speed: string, engine: Engine, engines: Array<Engine>, elo: number, color: ColorChoice, tutor: Tutor, vintage: string, level: number, module: string,
/**
 * The vintage programs that the player prefers.
 */
favourites: Array<string>, clock: string, clocks: Array<Choice>, book: string | null, bookPlays: { [key in string]: BookOptions }, books: Array<Choice>, profiles: Profiles, players: Array<PlayerChoice>, player: string | null, playerLimit: number, playerStatus: PlayerStatus,
/**
 * How the updates stand, in a line.
 */
updates: string, };

/**
 * The kinds of opponent.
 */
export type Engine = "HumanLike" | "Strong" | "Vintage";

/**
 * The side that a new game gives the player.
 */
export type ColorChoice = "White" | "Black" | "Random";

/**
 * What the tutor says of the player's moves.
 */
export type Tutor = "off" | "mistakes" | "players";

export type Sound = "off" | "essential" | "all";

/**
 * Whose moves the voice says.
 */
export type Talk = "opponent" | "both";

/**
 * One of a list, and its name in the device's language.
 */
export type Choice = { id: string, name: string, };

/**
 * The device's profiles.
 */
export type Profiles = {
/**
 * Of the list, for the commands that change it: none when the device keeps no profile.
 */
revision: number | null,
/**
 * How many the device keeps.
 */
limit: number, items: Array<DeviceProfile>, };

export type PlayerStatus = "ready" | "locked" | "loading" | "failed" | "damaged";

export type PlayerChoice = { id: string, name: string, elo: number | null, games: number, };

/**
 * How to play: a game to start, or a profile. The browsers keep theirs in this form, and in their
 * backups: a change of it must still read what they kept.
 */
export type Profile = { engine: Engine, color: ColorChoice, elo: number,
/**
 * The vintage program, its level counted from 1, and its cartridge: a set, `auto` or `none`.
 */
vintage: string, level: number, module: string, clock: string,
/**
 * Empty: no voice.
 */
voicePack: string,
/**
 * Empty: no book.
 */
bookFile: string, tutor: Tutor, bookSelection: 'weighted' | 'highest', bookMinimum: number, bookMoves: number | null, };

/**
 * A profile of the device.
 */
export type DeviceProfile = { name: string,
/**
 * What it needs that is not there.
 */
missing: string | null, engine: Engine, color: ColorChoice, elo: number,
/**
 * The vintage program, its level counted from 1, and its cartridge: a set, `auto` or `none`.
 */
vintage: string, level: number, module: string, clock: string,
/**
 * Empty: no voice.
 */
voicePack: string,
/**
 * Empty: no book.
 */
bookFile: string, tutor: Tutor, bookSelection: 'weighted' | 'highest', bookMinimum: number, bookMoves: number | null, };

/**
 * A vintage program.
 */
export type Program = { id: string,
/**
 * The set of the ROM archive that it needs.
 */
archive: string, name: string, maker: string, author: string, year: number, elo: number | null, processor: string | null,
/**
 * The one-based default when the player switches to this machine.
 */
first_level: number, availability: Availability,
/**
 * The cartridges on the card that it takes.
 */
modules: Array<string>, };

/**
 * The result of the card scan or the last successful import.
 */
export type Availability = "builtIn" | "complete" | "incomplete" | "missing";

/**
 * The updates, as the device's screen shows them.
 */
export type Updates = {
/**
 * Of what is shown, for the commands that act on it.
 */
revision: number, version: string,
/**
 * Whether the device can look for updates.
 */
enabled: boolean, headline: string, text: string, problem: boolean,
/**
 * Of the download, from 0 to 1.
 */
progress: number | null, checking: boolean,
/**
 * Whether an update waits for the restart that the player confirms on the device.
 */
ready: boolean, page: number, pages: number, rows: Array<Offer>, installed: Array<Installed>,
/**
 * Whether the offers may be ticked now.
 */
choose: boolean,
/**
 * Whether the device may open its own page now.
 */
open: boolean,
/**
 * What the buttons say, for those that may be used now.
 */
check: string | null, download: string | null, cancel: string | null, };

export type Installed = { id: string, title: string, size: number, status: Verification, };

export type Verification = "unchecked" | "matches" | "repair" | "unreadable";

/**
 * A line of the updates' list.
 */
export type Offer = { label: string, value: string,
/**
 * Its number, when it may be ticked.
 */
offer: number | null, selected: boolean | null, };

/**
 * The player's ratings.
 */
export type Progress = { elo: number | null,
/**
 * How many games count in it.
 */
games: number, provisional: boolean,
/**
 * The rating after each of the last games, the latest last.
 */
history: Array<number>,
/**
 * None without the puzzles on the card.
 */
puzzles: PuzzleProgress | null, };

export type PuzzleProgress = { elo: number, solved: number, failed: number, streak: number, history: Array<number>, };

/**
 * What the board knows of an explored position. Each source comes when it is ready.
 */
export type Exploration = { busy: boolean, opening: string | null, gameOver: boolean,
/**
 * The rating of the comparison, if one was asked for.
 */
elo: number | null, maia: Array<Candidate>, maiaBusy: boolean,
/**
 * The games counted in `moves`: none without an opening tree.
 */
sample: Sample | null, sampleBusy: boolean, moves: Array<TreeMove>,
/**
 * Who found the lines.
 */
source: string, depth: number, elapsedMs: number | null, computers: Array<Choice>, maxExtra: number, otherEngines: Array<EngineResult>, lines: Array<EngineLine>, };

/**
 * A move that Maia expects.
 */
export type Candidate = { uci: string, probability: number, };

/**
 * The games of the opening tree that were counted.
 */
export type Sample = { source: string,
/**
 * The players' ratings: none when all count.
 */
range: EloRange | null, games: number, };

export type EloRange = { from: number,
/**
 * None: and above.
 */
to: number | null, };

/**
 * A move of the opening tree, with its results from the point of view of the side to move.
 */
export type TreeMove = { uci: string, wins: number, draws: number, losses: number,
/**
 * The mean rating of those who played it.
 */
rating: number | null, };

/**
 * A line of the engine, or of the tablebases.
 */
export type EngineLine = {
/**
 * White's share of the evaluation bar, when the engine reports a score.
 */
share: number | null,
/**
 * In UCI.
 */
moves: Array<string>,
/**
 * White's score, as the device writes it.
 */
score: string,
/**
 * The distance to a capture or a pawn's move, from the tablebases.
 */
dtz: number | null, };

/**
 * What the analyst says of a replayed position.
 */
export type Verdict = {
/**
 * White's score, as the device writes it; the result once the game is over.
 */
score: string,
/**
 * White's chances, from 0 to 1: none without an evaluation.
 */
share: number | null,
/**
 * The best move, in UCI.
 */
best: string | null, };

/** What `GET /api/v1/…` answers. */
export type Readable = "readers" | "state" | "settings" | "voice" | "pgn" | "invitation" | "opponent" | "guest-qr" | "guest" | "games" | "repertoires" | "file" | "personal" | "record" | "rom";

/** What `POST /api/v1/…` takes. */
export type Writable = "readers" | "opponent" | "pair" | "ask" | "command" | "train" | "games" | "repertoires" | "record" | "rom";
