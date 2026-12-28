/** @import { WebError } from "./api-types.d.ts" */
/** @import { MessageId } from "./locale.js" */

/** What the page cannot do, with what it says to the player. */
export class Refusal extends Error {
  /**
   * @param {MessageId} id
   * @param {ErrorOptions} [options]
   */
  constructor(id, options) {
    super(id, options);
    this.id = id;
  }
}

/** What the player reads of each refusal of the board. @type {Record<WebError, MessageId>} */
export const refusals = {
  accessEnded: "access-ended",
  wrongPin: "wrong-pin",
  notUnderstood: "page-outdated",
  noAnswer: "no-answer",
  onlineGame: "online-game",
  phoneInUse: "phone-in-use",
  interruptedGame: "interrupted-game",
  staleGame: "game-changed",
  gamePaused: "game-paused",
  gameInProgress: "game-in-progress",
  notNow: "request-refused",
  boardBusy: "board-busy",
  boardDisconnected: "board-disconnected",
  boardMismatch: "keyboard-mismatch",
  illegalMove: "keyboard-illegal",
  notAvailable: "not-on-this-device",
  notOffered: "choice-gone",
  missingPart: "missing-part",
  noEngine: "no-analysis-engine",
  staleUpdate: "update-refused",
  invalidPosition: "invalid-position",
  invalidMoves: "invalid-moves",
  invalidMark: "mark-example",
  gameOver: "game-over",
  staleTrial: "analysis-ended",
  vintageFailure: "vintage-failure",
  staleProfiles: "profiles-changed",
  stalePlayer: "player-changed",
  invalidPlayerName: "invalid-player-name",
  invalidBroadcast: "invalid-broadcast",
  tooManyPlayers: "player-limit-reached",
  temporaryGuest: "visitor-no-library",
  invalidProfileName: "invalid-profile-name",
  nameTaken: "name-already-used",
  tooManyProfiles: "too-many-profiles",
  noCard: "no-card",
  cardFailed: "card-failed",
  transferFailed: "transfer-interrupted",
  fileNotFound: "file-not-found",
  fileExists: "file-exists",
  fileChanged: "repertoire-changed",
  fileTooLarge: "file-too-large",
  invalidFileName: "invalid-file-name",
  invalidGames: "invalid-games",
  invalidRepertoire: "not-a-repertoire",
  invalidRecord: "invalid-record",
  invalidRom: "invalid-rom",
  invalidRomLink: "rom-link-invalid",
  downloadFailed: "download-failed",
};

/** The board answered, and not with what was asked. */
export class Denied extends Refusal {
  /** @param {WebError} code */
  constructor(code) {
    super(refusals[code] ?? refusals.notUnderstood);
    this.code = code;
  }
}

/**
 * The text for any error: nothing when the player gave up what was under way.
 * @param {unknown} error
 * @returns {MessageId | null}
 */
export function explain(error) {
  if (error instanceof Refusal) return error.id;
  if (error instanceof Error && error.name === "AbortError") return null;
  return "invalid-request";
}
