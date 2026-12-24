/** The first match. Throws when the page doesn't hold what its script needs. */
export const one = <T extends Element = HTMLElement>(
  selector: string,
  root: ParentNode = document
) => {
  const found = root.querySelector<T>(selector);

  if (!found) {
    throw new Error(`Missing on this page: ${selector}`);
  }

  return found;
};

/** Plays a video. A browser may refuse, in Low Power Mode for example: then false, and the picture just stays. */
export const start = async (video: HTMLVideoElement) => {
  try {
    await video.play();

    return true;
  } catch {
    return false;
  }
};

/**
 * A browser stops videos on its own: when the Mac sleeps, on the way back to a page, to save power. It never starts
 * them again. `resume` is asked then, and on the next click or key, in case the browser waits for one before playing.
 */
export const recover = (videos: HTMLVideoElement[], resume: () => void) => {
  const visible = () => {
    if (!document.hidden) {
      resume();
    }
  };

  for (const video of videos) {
    video.addEventListener("pause", () => setTimeout(visible, 400));
  }

  addEventListener("pageshow", (e) => {
    // Back on a page Chrome kept: its videos stand still but count as playing until they are paused once.
    if (e.persisted) {
      for (const video of videos) {
        video.pause();
      }
    }

    visible();
  });

  for (const type of ["focus", "pointerdown", "keydown"]) {
    addEventListener(type, visible);
  }

  document.addEventListener("visibilitychange", visible);
};
