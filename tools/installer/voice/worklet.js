// Hands the microphone's sound to the page, 2048 samples at a time.
registerProcessor("tap", class extends AudioWorkletProcessor {
  constructor() {
    super();
    this.block = new Float32Array(2048);
    this.at = 0;
  }

  process([input]) {
    if (input.length) {
      for (const x of input[0]) {
        this.block[this.at++] = x;
        if (this.at === this.block.length) {
          this.port.postMessage(this.block.slice());
          this.at = 0;
        }
      }
    }
    return true;
  }
});
