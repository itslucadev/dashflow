// The water that shows how far a recording is. Everything follows the recording's clock: no clock, no movement.
const TURN = Math.PI * 2;

/** From one crest to the next, and the height of a crest, in px. */
const LENGTH = 78;
const SIZE = 14;

/** Narrow crests and wide troughs, as water has them. */
const PINCH = (LENGTH / TURN) * 0.62;

/** One layer: everything left of a crest at `x`. */
const layer = (
  ctx: CanvasRenderingContext2D,
  height: number,
  x: number,
  phase: number
) => {
  ctx.beginPath();
  ctx.moveTo(-60, -LENGTH);

  for (let y = -LENGTH; y <= height + LENGTH; y += 1.5) {
    const turn = (y / LENGTH) * TURN + phase;
    ctx.lineTo(x + (SIZE / 2) * Math.cos(turn), y - PINCH * Math.sin(turn));
  }

  ctx.lineTo(-60, height + LENGTH);
  ctx.fill();
};

export const pour = (canvas: HTMLCanvasElement, p: number, seconds: number) => {
  const { clientHeight: h, clientWidth: w } = canvas;
  const ctx = canvas.getContext("2d");

  if (!ctx || !w) {
    return;
  }

  const sharp = Math.min(devicePixelRatio, 2);
  const [wide, high] = [Math.round(w * sharp), Math.round(h * sharp)];

  if (canvas.width !== wide || canvas.height !== high) {
    canvas.width = wide;
    canvas.height = high;
  }

  ctx.setTransform(sharp, 0, 0, sharp, 0, 0);
  ctx.clearRect(0, 0, w, h);

  // Waiting options are dry.
  if (p <= 0) {
    return;
  }

  const edge = SIZE + 8;
  const x = (w + edge * 2) * p - edge;

  ctx.fillStyle = "rgb(169 195 255 / 0.55)";
  layer(ctx, h, x + SIZE * 0.45 + 2, 2 - seconds * 2.1);
  ctx.fillStyle = "#fff";
  layer(ctx, h, x + 2.5, seconds * 3);
  ctx.fillStyle = "#2350ee";
  layer(ctx, h, x, seconds * 3 - 0.12);
};
