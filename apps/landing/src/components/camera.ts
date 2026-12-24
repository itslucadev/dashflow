// The hero opens with the display's wallpaper filling the window, behind the headline. The page then holds still while the camera backs off.
import { one } from "../dom";

const clamp = (n: number) => Math.min(1, Math.max(0, n));
const ease = (p: number) => p * p * (3 - 2 * p);

const span = (p: number, from: number, to: number) =>
  clamp((p - from) / (to - from));

/** The picture's place on the drawn display, as shares of it. */
const picture = {
  height: 672 / 1010,
  left: 26 / 1246,
  top: 26 / 1010,
  width: 1194 / 1246,
};

/** Follows the scrolling. `wake` is told whenever the recording comes into sight or leaves it. */
export const backOff = (wake: (awake: boolean) => void) => {
  const hero = one(".hero");
  const pin = one(".pin", hero);
  const text = one(".say", hero);
  const demo = one("#demo");
  const mac = one(".mac", demo);
  const tabs = one(".tabs", demo);
  let now = -1;
  let frame = 0;
  let then = 0;
  let awake = false;

  const draw = (p: number) => {
    const { offsetHeight: height, offsetWidth: width } = mac;

    // At first the picture is a little larger than the window, so its edge is out of sight.
    const near =
      1.02 *
      Math.max(
        pin.clientWidth / (picture.width * width),
        pin.clientHeight / (picture.height * height)
      );

    // Sizes change by factors: this way the camera moves evenly, without a rush at the end.
    const size = near ** (1 - ease(span(p, 0, 0.82)));
    const share = near > 1.001 ? (size - 1) / (near - 1) : 0;
    const x = (0.5 - picture.left - picture.width / 2) * width * size;

    const y =
      pin.clientHeight / 2 -
      demo.offsetTop -
      mac.offsetTop -
      height / 2 +
      (0.5 - picture.top - picture.height / 2) * height * near;

    mac.style.transform = `translate(${(x * share).toFixed(2)}px, ${(y * share).toFixed(2)}px) scale(${size.toFixed(4)})`;
    pin.style.setProperty("--near", (1 - span(p, 0.1, 0.5)).toFixed(3));

    const gone = span(p, 0.02, 0.3);
    text.style.opacity = String(1 - gone);
    text.style.translate = `0 ${(-70 * gone).toFixed(1)}px`;
    text.style.visibility = gone === 1 ? "hidden" : "visible";

    const here = span(p, 0.5, 0.74);
    tabs.style.opacity = String(here);
    tabs.style.visibility = here ? "visible" : "hidden";

    if (awake !== p >= 0.46) {
      awake = p >= 0.46;
      wake(awake);
    }
  };

  const step = (time: number) => {
    const to = clamp(
      -hero.getBoundingClientRect().top / (hero.offsetHeight - innerHeight)
    );

    // A wheel moves in jumps. This catches up in about a tenth of a second, at any frame rate.
    const passed = Math.min(50, time - then);
    then = time;
    now =
      now < 0 || Math.abs(to - now) < 0.0004
        ? to
        : now + (to - now) * (1 - Math.exp(-passed / 55));
    draw(now);
    frame = now === to ? 0 : requestAnimationFrame(step);
  };

  const ask = () => {
    if (!frame) {
      then = performance.now() - 16;
      frame = requestAnimationFrame(step);
    }
  };

  addEventListener("scroll", ask, { passive: true });
  new ResizeObserver(() => {
    now = -1;
    ask();
  }).observe(pin);
};
