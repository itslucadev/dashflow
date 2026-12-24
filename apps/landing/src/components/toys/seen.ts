/** Calls `change` whenever `element` comes on screen or leaves it. `share` is how much of it has to be visible. */
export const seen = (
  element: Element,
  share: number,
  change: (visible: boolean) => void
) => {
  new IntersectionObserver(
    (entries) => {
      // A busy page reports several changes at once: only the last one still holds.
      change(entries.at(-1)?.isIntersecting ?? false);
    },
    { threshold: share }
  ).observe(element);
};

/** Calls `load` once, a little before `element` scrolls in. */
export const soon = (element: Element, load: () => void) => {
  new IntersectionObserver(
    (entries, observer) => {
      if (entries.some((e) => e.isIntersecting)) {
        observer.disconnect();
        load();
      }
    },
    { rootMargin: "600px" }
  ).observe(element);
};

export const still = matchMedia("(prefers-reduced-motion: reduce)").matches;

/** The element around the place of an event that matches, if there is one. */
export const around = (event: Event, selector: string) =>
  event.target instanceof Element
    ? event.target.closest<HTMLElement>(selector)
    : null;

export const inside = (box: Element, target: EventTarget | null) =>
  target instanceof Node && box.contains(target);

/** Arrow keys walk through a menu and wrap around. True when `event` was one of them. */
export const walk = (event: KeyboardEvent, items: HTMLElement[]) => {
  const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];

  if (!step) {
    return false;
  }

  const now = items.findIndex((i) => i.matches(":focus"));

  event.preventDefault();
  items[(now + step + items.length) % items.length].focus();

  return true;
};

export const wait = async (ms: number) => {
  const { promise, resolve } = Promise.withResolvers<null>();

  setTimeout(() => resolve(null), ms);
  await promise;
};

/** Plays steps in a loop while told to. Each step waits its own time, a pause keeps its place. */
export const story = (steps: { run: () => void; wait: number }[]) => {
  let at = 0;
  let timer = 0;

  const next = () => {
    const { run, wait: pause } = steps[at];

    run();
    at = (at + 1) % steps.length;
    timer = window.setTimeout(next, pause);
  };

  return (on: boolean) => {
    clearTimeout(timer);

    if (on) {
      timer = window.setTimeout(next, 500);
    }
  };
};
