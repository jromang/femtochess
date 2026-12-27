import { paper, pieces, tile } from "./board.js";
import { Refusal } from "./errors.js";

/** @typedef {{x: number, y: number}} Point */
/** @typedef {{piece: string, uncertain: boolean}} Reading */

const size = 24;
const area = size * size;

/**
 * Check winding and reject corners too close together for a meaningful sample.
 * @param {Point[]} points
 */
export function validCorners(points) {
  return (
    points.length === 4 &&
    points.every((a, i) => {
      const b = points[(i + 1) % 4],
        c = points[(i + 2) % 4];
      return (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x) >= ((8 * size) / 2) ** 2;
    })
  );
}

/**
 * Sample the centre of each pixel between the four selected corners.
 * @param {ImageData} image
 * @param {Point[]} corners
 * @param {number} index
 */
function sample(image, corners, index) {
  const values = new Float32Array(area);
  const [a, b, c, d] = corners;
  for (let i = 0; i < area; i++) {
    const u = ((index % 8) + ((i % size) + 0.5) / size) / 8;
    const v = (Math.floor(index / 8) + (Math.floor(i / size) + 0.5) / size) / 8;
    const x = Math.floor((1 - v) * (a.x * (1 - u) + b.x * u) + v * (d.x * (1 - u) + c.x * u));
    const y = Math.floor((1 - v) * (a.y * (1 - u) + b.y * u) + v * (d.y * (1 - u) + c.y * u));
    if (x < 0 || y < 0 || x >= image.width || y >= image.height) throw new Refusal("photo-corners");
    const j = 4 * (image.width * y + x);
    values[i] = (image.data[j] + 2 * image.data[j + 1] + image.data[j + 2]) / 4;
  }
  return values;
}

/** The local piece sheet supplies all the examples. No photo or weights leave the browser. */
async function examples() {
  const sprite = new Image();
  sprite.src = "/pieces.svg";
  await sprite.decode();
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = size;
  const ctx = paper(canvas);
  return [...pieces].map((piece) => {
    const [col, row] = tile(piece);
    const variants = [0.78, 0.9, 1, 1.1].map((scale) => {
      const edge = size * scale,
        start = (size - edge) / 2;
      ctx.clearRect(0, 0, size, size);
      ctx.drawImage(sprite, col * 100, row * 100, 100, 100, start, start, edge, edge);
      return ctx.getImageData(0, 0, size, size).data;
    });
    return { piece, variants };
  });
}

/**
 * Compare ink against the local paper colour. The outer border may contain grid lines.
 * @param {Float32Array} values
 * @param {Uint8ClampedArray} example
 * @param {number} background
 */
function distance(values, example, background) {
  let best = Infinity;
  for (let dy = -1; dy <= 1; dy++)
    for (let dx = -1; dx <= 1; dx++) {
      let sum = 0;
      for (let y = 2; y < size - 2; y++) {
        for (let x = 2; x < size - 2; x++) {
          const i = size * y + x;
          const j = 4 * (i + dy * size + dx);
          const delta = values[i] - background - ((example[j] - background) * example[j + 3]) / 255;
          sum += delta * delta;
        }
      }
      best = Math.min(sum, best);
    }
  return best;
}

/**
 * @param {Float32Array} values
 * @param {Awaited<ReturnType<typeof examples>>} samples
 * @returns {Reading}
 */
function recognise(values, samples) {
  const rim = [];
  for (let i = 0; i < area; i++) {
    const x = i % size,
      y = Math.floor(i / size);
    if (Math.min(x, y, size - 1 - x, size - 1 - y) === 1) rim.push(values[i]);
  }
  rim.sort((a, b) => a - b);
  const background = rim[Math.floor(rim.length / 2)];
  let ink = 0;
  for (let y = 2; y < size - 2; y++)
    for (let x = 2; x < size - 2; x++) {
      ink += (values[size * y + x] - background) ** 2;
    }
  const noise = ink / (size - 4) ** 2;
  if (noise < 400) return { piece: " ", uncertain: noise > 120 };
  const scores = samples
    .map(({ piece, variants }) => ({
      piece,
      score: Math.min(...variants.map((example) => distance(values, example, background))),
    }))
    .sort((a, b) => a.score - b.score);
  const [best, second] = scores;
  return {
    piece: best.score < ink ? best.piece : " ",
    uncertain: best.score > ink * 0.28 || second.score < best.score * 1.25,
  };
}

/**
 * @param {ImageData} image
 * @param {Point[]} corners
 */
export async function scan(image, corners) {
  if (!validCorners(corners)) throw new Refusal("photo-corners");
  const samples = await examples();
  return Array.from({ length: 64 }, (_, i) => recognise(sample(image, corners, i), samples));
}
