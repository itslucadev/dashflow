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
  // Once its file couldn't be fetched, a video refuses to play until it is loaded anew.
  if (video.error) {
    video.load();
  }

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
 * Also when a video couldn't be fetched, after a pause that grows, and as soon as the connection is back.
 */
export const recover = (videos: HTMLVideoElement[], resume: () => void) => {
  const visible = () => {
    if (!document.hidden) {
      resume();
    }
  };

  for (const video of videos) {
    let wait = 1000;

    video.addEventListener("pause", () => {
      if (!video.error) {
        setTimeout(visible, 400);
      }
    });
    video.addEventListener("error", () => {
      setTimeout(visible, wait);
      wait = Math.min(wait * 2, 30_000);
    });
    video.addEventListener("playing", () => {
      wait = 1000;
    });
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

  for (const type of ["focus", "online", "pointerdown", "keydown"]) {
    addEventListener(type, visible);
  }

  document.addEventListener("visibilitychange", visible);
};
