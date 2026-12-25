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

/** The board answered, and not with what was asked. */
export class Denied extends Refusal {
  /** @param {number} status */
  constructor(status) {
    super(status === 403 ? "access-ended" : status === 404 ? "file-not-found" : "request-refused");
    this.status = status;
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
