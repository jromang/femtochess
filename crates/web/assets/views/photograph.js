import { draw, paper, pieceLabel, pieces } from "../board.js";
import { $, button, choose, input, modal, node, onceClosed, row, title } from "../dom.js";
import { explain, Refusal } from "../errors.js";
import { t } from "../locale.js";
import { placementOf, squareName } from "../position.js";
import { scan, validCorners } from "../recognition.js";
import { isOwner, store } from "../store.js";

/** @import { Point, Reading } from "../recognition.js" */
/** @typedef {(fen: string) => void} Apply */

/** The photo is read locally. Keep a single reduced raster for framing and sampling.
 * @param {File} file
 */
async function raster(file) {
  if (!file.size || file.size > 12 * 1024 * 1024) throw new Refusal("file-too-large");
  if (!["image/jpeg", "image/png"].includes(file.type)) throw new Refusal("photo-invalid");
  const image = await createImageBitmap(file).catch((cause) => {
    throw new Refusal("photo-invalid", { cause });
  });
  try {
    if (image.width * image.height > 24000000 || Math.min(image.width, image.height) < 96)
      throw new Refusal("photo-size");
    const scale = Math.min(1, 1280 / Math.max(image.width, image.height));
    const canvas = node("canvas");
    canvas.width = Math.round(image.width * scale);
    canvas.height = Math.round(image.height * scale);
    const ctx = paper(canvas);
    ctx.fillStyle = "#fff";
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.drawImage(image, 0, 0, canvas.width, canvas.height);
    return ctx.getImageData(0, 0, canvas.width, canvas.height);
  } finally {
    image.close();
  }
}

/** @param {Apply} apply */
export function photograph(apply) {
  const files = input(t("photo-import"));
  files.type = "file";
  files.accept = "image/png,image/jpeg";
  const stage = node("div");
  const error = node("p", "", "corrections");
  error.setAttribute("role", "alert");
  let generation = 0;
  files.onchange = async () => {
    const file = files.files?.[0];
    const request = ++generation;
    stage.replaceChildren();
    error.textContent = "";
    if (!file) return;
    try {
      const image = await raster(file);
      if (request !== generation) return;
      frame(stage, image, async (points) => {
        const positions = await scan(image, points);
        if (request === generation) review(stage, positions, apply);
      });
    } catch (problem) {
      if (request === generation) error.textContent = t(explain(problem) ?? "photo-invalid");
    }
  };
  modal(title(t("photo-import")), node("small", t("photo-local")), files, error, stage);
  onceClosed(() => {
    generation++;
    stage.replaceChildren();
    files.value = "";
  });
}

/**
 * @param {HTMLElement} stage
 * @param {ImageData} image
 * @param {(points: Point[]) => Promise<void>} read
 */
function frame(stage, image, read) {
  const photo = node("canvas", "", "photo-preview");
  const { width: w, height: h } = image;
  photo.width = w;
  photo.height = h;
  const ctx = paper(photo);
  /** @type {Point[]} */
  const points = [];
  const help = node("small");
  help.setAttribute("aria-live", "polite");
  const readBoard = button(
    t("preview"),
    () =>
      read(
        points.length
          ? [...points]
          : [
              { x: 0, y: 0 },
              { x: w, y: 0 },
              { x: w, y: h },
              { x: 0, y: h },
            ],
      ),
    "",
  );
  function paint() {
    ctx.putImageData(image, 0, 0);
    ctx.fillStyle = "#eb7200";
    ctx.strokeStyle = ctx.fillStyle;
    ctx.lineWidth = Math.max(2, w / 200);
    ctx.beginPath();
    for (const { x, y } of points) {
      ctx.lineTo(x, y);
      const r = ctx.lineWidth * 2;
      ctx.fillRect(x - r, y - r, 2 * r, 2 * r);
    }
    if (points.length === 4) ctx.closePath();
    ctx.stroke();
    readBoard.disabled = points.length > 0 && !validCorners(points);
    help.textContent =
      points.length === 4 && readBoard.disabled
        ? t("photo-corners")
        : `${t("photo-frame")} · ${points.length}/4`;
  }
  photo.onclick = (event) => {
    const rect = photo.getBoundingClientRect();
    if (points.length === 4) points.length = 0;
    points.push({
      x: ((event.clientX - rect.left) * w) / rect.width,
      y: ((event.clientY - rect.top) * h) / rect.height,
    });
    paint();
  };
  stage.replaceChildren(
    help,
    photo,
    row(
      button(t("photo-reset"), () => {
        points.length = 0;
        paint();
      }),
      readBoard,
    ),
  );
  paint();
}

/**
 * @param {HTMLElement} stage
 * @param {Reading[]} readings
 * @param {Apply} apply
 */
function review(stage, readings, apply) {
  const target = node("div", "", "mini-board photo-result");
  const controls = node("div");
  const status = node("p");
  let black = false;
  let fen = "";
  function paint() {
    const squares = readings.map((_, i) => squareName(black ? 63 - i : i));
    const order = readings.map((r) => r.piece);
    fen = `${placementOf(black ? order.reverse() : order)} w - - 0 1`;
    const marked = squares.filter((_, i) => readings[i].uncertain);
    status.textContent = [t("to-review"), ...marked].join(" · ");
    draw(fen, (square) => select(squares.indexOf(square)), { target, marked, reversed: black });
    const first = readings.findIndex((r) => r.uncertain);
    select(Math.max(first, 0));
    /** @param {number} index */
    function select(index) {
      const entry = readings[index];
      const options = [...` ${pieces}`].map((p) => /** @type {const} */ ([p, pieceLabel(p)]));
      const field = choose(squares[index], options, entry.piece);
      controls.replaceChildren(
        row(
          field.label,
          button(t("photo-check"), () => {
            readings[index] = { piece: field.select.value, uncertain: false };
            paint();
          }),
        ),
      );
    }
  }
  stage.replaceChildren(
    status,
    target,
    controls,
    node("small", t("photo-review")),
    row(
      button(t("flip"), () => {
        black = !black;
        paint();
      }),
      button(
        t("photo-edit"),
        () => {
          if (!isOwner() || store.tab !== "Analyse") return;
          $("modal").close();
          apply(fen);
        },
        "",
      ),
    ),
  );
  paint();
}
