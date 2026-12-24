// PROTOTYPE. The water that shows how far a recording is. Everything follows the recording's clock: no clock, no movement.
const TURN = Math.PI * 2;

const colors = {
  deep: { back: "rgb(169 195 255 / 0.35)", foam: "#a9c3ff", front: "#0a1fa6" },
  glass: {
    back: "rgb(255 255 255 / 0.16)",
    foam: "rgb(255 255 255 / 0.55)",
    front: "rgb(94 132 255 / 0.55)",
  },
  ocean: { back: "rgb(169 195 255 / 0.55)", foam: "#fff", front: "#2350ee" },
};

/** From one crest to the next, in px. */
const lengths = new Map([
  ["rise", 92],
  ["side", 78],
  ["surf", 44],
]);

const strokes = {
  deep: "#a9c3ff",
  glass: "rgb(255 255 255 / 0.7)",
  ocean: "#fff",
};

type Color = keyof typeof colors;

const isColor = (name: string): name is Color => name in colors;

interface Look {
  color: string;
  wave: string;
  /** Height of the crest in px. */
  size: number;
  /** 1 is calm. */
  speed: number;
}

/** One layer: the water behind a crest at `at`, along the long (`rise`) or the short side of the tab. */
const layer = (
  ctx: CanvasRenderingContext2D,
  [along, across]: [number, number],
  at: number,
  phase: number,
  look: Look,
  put: (a: number, c: number) => [number, number]
) => {
  const surf = look.wave === "surf";
  const length = lengths.get(look.wave) ?? 78;

  // Narrow crests and wide troughs, as water has them.
  const pinch =
    ((length / TURN) * 0.62 * Math.min(look.size, 14) * (surf ? 0.4 : 1)) / 14;

  ctx.beginPath();
  ctx.moveTo(...put(-length, -across - 60));

  for (let a = -length; a <= along + length; a += 1.5) {
    const turn = (a / length) * TURN + phase;
    // Surf falls over to one side, the higher the further.
    const fall = surf ? 1.5 * look.size * ((1 + Math.cos(turn)) / 2) ** 2 : 0;
    ctx.lineTo(
      ...put(
        a - pinch * Math.sin(turn) + fall,
        at + (look.size / (surf ? 1.2 : 2)) * Math.cos(turn)
      )
    );
  }

  ctx.lineTo(...put(along + length, -across - 60));
  ctx.fill();
};

export const pour = (
  canvas: HTMLCanvasElement,
  p: number,
  seconds: number,
  look: Look
) => {
  const { clientHeight: h, clientWidth: w } = canvas;
  const ctx = canvas.getContext("2d");

  if (!ctx || !w) {
    return;
  }

  const sharp = Math.min(devicePixelRatio, 2);

  if (
    canvas.width !== Math.round(w * sharp) ||
    canvas.height !== Math.round(h * sharp)
  ) {
    canvas.width = Math.round(w * sharp);
    canvas.height = Math.round(h * sharp);
  }

  ctx.setTransform(sharp, 0, 0, sharp, 0, 0);
  ctx.clearRect(0, 0, w, h);

  if (p <= 0) {
    return;
  }

  const color = isColor(look.color) ? look.color : "ocean";
  const paint = colors[color];
  const flow = seconds * look.speed;

  if (look.wave === "line") {
    const end = 18 + (w - 36) * p;
    ctx.beginPath();

    for (let x = 18; x <= end; x += 1.5) {
      // Flat where it starts, highest at its head.
      const high = (look.size / 4) * Math.min(1, (x - 18) / 60);
      ctx.lineTo(x, h - 9 + high * Math.sin((x / 30) * TURN - flow * 5));
    }

    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    ctx.lineWidth = 3;
    ctx.strokeStyle = strokes[color];
    ctx.stroke();

    return;
  }

  const rise = look.wave === "rise";
  const [along, across] = rise ? [w, h] : [h, w];

  const put = (a: number, c: number): [number, number] =>
    rise ? [a, h - c] : [c, a];

  const edge = look.size + 8;
  const at = -edge + (across + edge * 2) * p;
  const size: [number, number] = [along, across];

  ctx.fillStyle = paint.back;
  layer(
    ctx,
    size,
    at + look.size * 0.45 + 2,
    -flow * 2.1 + 2,
    { ...look, wave: look.wave === "surf" ? "side" : look.wave },
    put
  );

  // The foam is a rim: the water itself is cut out of it, so see-through water stays clean.
  ctx.fillStyle = paint.foam;
  layer(ctx, size, at + 2.5, flow * 3, look, put);
  ctx.globalCompositeOperation = "destination-out";
  ctx.fillStyle = "#000";
  layer(ctx, size, at, flow * 3 - 0.12, look, put);
  ctx.globalCompositeOperation = "source-over";
  ctx.fillStyle = paint.front;
  layer(ctx, size, at, flow * 3 - 0.12, look, put);
};
