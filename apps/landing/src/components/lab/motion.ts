// PROTOTYPE. What scrolling does to the device in the hero. `data-scroll` on #demo:
// off: nothing. tilt: straightens while it scrolls by. stage: the page holds while it opens and grows. zoom: the page holds until the screen fills it.
import { one } from "../../dom";

const clamp = (n: number, low = 0, high = 1) =>
  Math.min(high, Math.max(low, n));

const mix = (from: number, to: number, p: number) => from + (to - from) * p;
const ease = (p: number) => p * p * (3 - 2 * p);

const span = (p: number, from: number, to: number) =>
  clamp((p - from) / (to - from));

/** The picture's place on each device, as shares of the device: left, top, width, height. */
const screens = {
  display: [26 / 1246, 26 / 1010, 1194 / 1246, 672 / 1010],
  macbook: [0.1291, 0.0563, 0.7418, 0.6384],
};

// The lid's own easing (--swing), read backwards: scrolling already sets the pace, so an angle has to find its moment.
const swing = [
  0, 0.0013, 0.0067, 0.0169, 0.0322, 0.0526, 0.0778, 0.1074, 0.1411, 0.1783,
  0.2186, 0.2614, 0.3061, 0.3522, 0.3992, 0.4466, 0.4939, 0.5405, 0.5862,
  0.6304, 0.6729, 0.7133, 0.7514, 0.7869, 0.8197, 0.8496, 0.8765, 0.9005,
  0.9215, 0.9395, 0.9548, 0.9673, 0.9774, 0.9852, 0.991, 0.995, 0.9976, 0.9991,
  0.9998, 1, 1,
];

const moment = (open: number) => {
  const i = Math.max(
    1,
    swing.findIndex((s) => s >= open)
  );

  return (
    (i - 1 + (open - swing[i - 1]) / (swing[i] - swing[i - 1] || 1)) /
    (swing.length - 1)
  );
};

export const follow = () => {
  const hero = one(".hero");
  const pin = one(".pin", hero);
  const text = one(".say", hero);
  const demo = one("#demo");
  const mac = one(".mac", demo);
  const body = one(".body", demo);
  const tabs = one(".tabs", demo);
  const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
  let lid: Animation[] = [];
  let now = -1;
  let frame = 0;

  const open = (share: number, lit = false) => {
    const shut = demo.dataset.device === "macbook" && share < 0.999;

    if (shut && !lid.length) {
      mac.classList.add("closed", "opening");
      lid = mac
        .getAnimations({ subtree: true })
        .filter(
          (a) => a instanceof CSSAnimation && a.animationName.startsWith("lid-")
        );

      for (const a of lid) {
        a.pause();
      }
    }

    if (!shut && lid.length) {
      mac.classList.remove("closed", "opening");
      lid = [];
    }

    for (const a of lid) {
      const target =
        a.effect instanceof KeyframeEffect ? a.effect.target : null;

      // `lit`: the screen is on from the start.
      const light = lit && target?.matches(".inside, .front .shell");
      a.currentTime = light ? 2700 : 300 + 2400 * moment(share);
    }

    const asleep = shut && !lit && share < 0.62;

    if (asleep !== demo.classList.contains("asleep")) {
      demo.classList.toggle("asleep", asleep);
      demo.dispatchEvent(new Event("wake"));
    }
  };

  const reset = () => {
    text.style.cssText = "";
    mac.style.transform = "";
    pin.style.setProperty("--p", "0");
    body.style.setProperty("--lean", "0deg");
  };

  const top = (el: HTMLElement) => {
    let y = 0;

    for (
      let e: Element | null = el;
      e instanceof HTMLElement && e !== pin;
      e = e.offsetParent
    ) {
      y += e.offsetTop;
    }

    return y;
  };

  const draw = (p: number) => {
    const mode = demo.dataset.scroll;
    const mb = demo.dataset.device === "macbook";
    const width = mac.offsetWidth;
    const height = mac.offsetHeight;
    const y = top(mac);

    if (mode === "tilt") {
      const e = ease(p);
      open(mb ? mix(0.5, 1, e) : 1, true);
      body.style.setProperty("--lean", mb ? "0deg" : `${mix(38, 0, e)}deg`);
      mac.style.transform = `scale(${mix(mb ? 0.94 : 0.9, 1, e)})`;

      return;
    }

    const ceiling = 96;
    const floor = tabs.offsetTop - 22;
    // The device's middle and size at both ends of the way.
    const under = text.offsetTop + text.offsetHeight + 20;
    let z0 = Math.min((floor - under) / height, (pin.clientWidth - 24) / width);
    let c0 = (under + floor) / 2;
    let c1 = 0;
    let z1 = 1;
    const go = ease(span(p, 0, 0.78));

    if (mode === "stage") {
      z1 = Math.min((floor - ceiling) / height, (pin.clientWidth - 40) / width);
      c1 = (ceiling + floor) / 2;

      if (mb) {
        // Shut, it is only the lower quarter of its picture. That quarter lies in the middle of the free space.
        z0 = Math.min(1.12, (pin.clientWidth - 40) / width);
        c0 -= 0.36 * height * z0;
      } else {
        // Leaning back, it looks lower than it is.
        z0 *= 1.12;
      }

      open(mb ? ease(span(p, 0.03, 0.72)) : 1);
      body.style.setProperty("--lean", mb ? "0deg" : `${mix(40, 0, go)}deg`);
    } else {
      const [, sy, , sh] = screens[mb ? "macbook" : "display"];
      open(1);
      body.style.setProperty("--lean", "0deg");
      // All of the picture stays between the header and the options. The bezel leaves the window at the sides.
      // On a phone it stops while the launcher, six tenths of the screen, still fits.
      z1 = Math.min(
        (floor + 8 - 44) / (sh * height),
        pin.clientWidth / (0.6 * width)
      );
      c1 = (floor + 52) / 2 - z1 * height * (sy + sh / 2 - 0.5);
    }

    const grow = mode === "zoom" ? z0 * (z1 / z0) ** go : mix(z0, z1, go);

    // Zooming into a point: the way there has to follow the size, or the device swings past it.
    const way =
      mode === "zoom" && Math.abs(z1 - z0) > 0.01
        ? (grow - z0) / (z1 - z0)
        : go;

    mac.style.transform = `translateY(${(mix(c0, c1, way) - y - height / 2).toFixed(2)}px) scale(${grow.toFixed(4)})`;
    pin.style.setProperty(
      "--p",
      mode === "zoom" ? String(span(p, 0.12, 0.36)) : "0"
    );

    const gone = span(p, 0.04, 0.34);
    text.style.opacity = String(1 - gone);
    text.style.transform = `translateY(${(-90 * ease(gone)).toFixed(1)}px)`;
    text.style.visibility = gone === 1 ? "hidden" : "visible";
  };

  const target = () => {
    const y = scrollY - (hero.getBoundingClientRect().top + scrollY);

    if (demo.dataset.scroll === "tilt") {
      const middle = top(mac) + mac.offsetHeight / 2;

      return clamp(y / Math.max(220, middle - innerHeight * 0.5));
    }

    return clamp(y / (hero.offsetHeight - innerHeight));
  };

  const step = () => {
    frame = 0;

    if (demo.dataset.scroll === "off") {
      return;
    }

    const to = target();
    // A wheel moves in jumps. This catches up within a few frames.
    now = now < 0 || Math.abs(to - now) < 0.0004 ? to : now + (to - now) * 0.22;
    draw(now);

    if (now !== to) {
      frame = requestAnimationFrame(step);
    }
  };

  const ask = () => {
    frame ||= requestAnimationFrame(step);
  };

  /** After every change in the panel. */
  const apply = () => {
    if (reduced) {
      demo.dataset.scroll = "off";
    }

    hero.dataset.scroll = demo.dataset.scroll;
    open(1);
    reset();
    now = -1;
    ask();
  };

  addEventListener("scroll", ask, { passive: true });
  new ResizeObserver(() => {
    now = -1;
    ask();
  }).observe(pin);

  return apply;
};
