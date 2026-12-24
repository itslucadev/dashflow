// PROTOTYPE. What scrolling does to the device in the hero. `data-scroll` on #demo:
// off: nothing. container: large and leaning back a little, straight once it is in the middle; the MacBook opens instead (Aceternity's
// Container Scroll: 20 to 0 degrees, 1.05 to 1). rise: it slides up over the headline (Paste). pull: the wallpaper turns out to be its
// screen, the page holds while the camera backs off (Apple's Studio Display page).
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
  let then = 0;
  const macbook = () => demo.dataset.device === "macbook";

  const sleep = (asleep: boolean) => {
    if (asleep !== demo.classList.contains("asleep")) {
      demo.classList.toggle("asleep", asleep);
      demo.dispatchEvent(new Event("wake"));
    }
  };

  const open = (share: number) => {
    const ajar = macbook() && share < 0.999;

    if (ajar && !lid.length) {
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

    if (!ajar && lid.length) {
      mac.classList.remove("closed", "opening");
      lid = [];
    }

    for (const a of lid) {
      const part = a.effect instanceof KeyframeEffect ? a.effect.target : null;

      // The screen is on from the start.
      a.currentTime = part?.matches(".inside, .front .shell")
        ? 2700
        : 300 + 2400 * moment(share);
    }
  };

  const reset = () => {
    text.style.cssText = "";
    mac.style.cssText = "";
    pin.style.setProperty("--near", "0");
    body.style.setProperty("--lean", "0deg");
    tabs.style.cssText = "";
    demo.classList.remove("asleep");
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

  /** Where the middle of the screen lies in the hero, unmoved. */
  const middle = () => {
    const [, sy, , sh] = screens[macbook() ? "macbook" : "display"];

    return top(mac) + mac.offsetHeight * (sy + sh / 2);
  };

  const pull = (p: number) => {
    const [sx, sy, sw, sh] = screens[macbook() ? "macbook" : "display"];
    const width = mac.offsetWidth;
    const height = mac.offsetHeight;

    // At first the screen is a little larger than the window, so its edge is out of sight.
    const near =
      (macbook() ? 1.1 : 1.02) *
      Math.max(
        pin.clientWidth / (sw * width),
        pin.clientHeight / (sh * height)
      );

    const go = ease(span(p, 0, 0.82));
    // Sizes change by factors: this way the camera moves evenly, without a rush at the end.
    const size = near ** (1 - go);
    const far = near > 1.001 ? (size - 1) / (near - 1) : 0;
    const dx = (0.5 - sx - sw / 2) * width;
    const from = pin.clientHeight / 2 - top(mac) - height / 2;
    const dy = (0.5 - sy - sh / 2) * height;

    mac.style.transform = `translate(${(dx * size * far).toFixed(2)}px, ${((from + dy * near) * far).toFixed(2)}px) scale(${size.toFixed(4)})`;
    pin.style.setProperty("--near", (1 - span(p, 0.1, 0.5)).toFixed(3));

    const gone = span(p, 0.02, 0.3);
    text.style.opacity = String(1 - gone);
    text.style.translate = `0 ${(-70 * gone).toFixed(1)}px`;
    text.style.visibility = gone === 1 ? "hidden" : "visible";

    const here = span(p, 0.5, 0.74);
    tabs.style.opacity = String(here);
    tabs.style.visibility = here ? "visible" : "hidden";
    sleep(p < 0.46);
  };

  const draw = (p: number) => {
    const mode = demo.dataset.scroll;

    if (mode === "pull") {
      open(1);
      pull(p);

      return;
    }

    if (mode === "container") {
      open(macbook() ? mix(0.5, 1, p) : 1);
      body.style.setProperty(
        "--lean",
        macbook() ? "0deg" : `${mix(20, 0, p)}deg`
      );
      mac.style.transform = `scale(${mix(macbook() ? 1 : 1.05, 1, p)})`;
      text.style.translate = `0 ${mix(0, -100, p).toFixed(1)}px`;

      return;
    }

    open(1);
    mac.style.transform = `scale(${mix(0.9, 1, ease(p)).toFixed(4)})`;
    text.style.translate = `0 ${(way() * p * 0.42).toFixed(1)}px`;
    text.style.opacity = String(1 - span(p, 0.25, 0.85));
  };

  /** How far the page scrolls until the motion is over. */
  const way = () =>
    demo.dataset.scroll === "pull"
      ? hero.offsetHeight - innerHeight
      : Math.max(200, middle() - innerHeight * 0.5);

  const target = () => clamp(-hero.getBoundingClientRect().top / way());

  const step = (time: number) => {
    frame = 0;

    if (demo.dataset.scroll === "off") {
      return;
    }

    const to = target();
    // A wheel moves in jumps. This catches up in about a tenth of a second, at any frame rate.
    const passed = Math.min(50, time - then);
    then = time;
    now =
      now < 0 || Math.abs(to - now) < 0.0004
        ? to
        : now + (to - now) * (1 - Math.exp(-passed / 55));
    draw(now);

    if (now !== to) {
      frame = requestAnimationFrame(step);
    }
  };

  const ask = () => {
    if (!frame) {
      then = performance.now() - 16;
      frame = requestAnimationFrame(step);
    }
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
