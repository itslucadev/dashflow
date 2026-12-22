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
