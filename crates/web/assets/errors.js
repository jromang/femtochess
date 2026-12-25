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
