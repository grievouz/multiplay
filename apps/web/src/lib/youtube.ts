// Minimal typings for the YouTube IFrame Player API (the bits we use).
export type YTPlayer = {
  playVideo(): void;
  pauseVideo(): void;
  seekTo(seconds: number, allowSeekAhead: boolean): void;
  setVolume(volume: number): void;
  loadVideoById(options: { videoId: string; startSeconds?: number }): void;
  destroy(): void;
};

type YTPlayerEvent = { target: YTPlayer; data: number };

type YTPlayerOptions = {
  width?: string | number;
  height?: string | number;
  videoId: string;
  // Privacy-enhanced host (youtube-nocookie.com) — embeds don't carry the
  // viewer's signed-in session, so YouTube treats each player as anonymous and
  // doesn't enforce its one-stream-per-account limit (the "playing on another
  // device" pause that otherwise breaks simultaneous playback).
  host?: string;
  playerVars?: Record<string, string | number>;
  events?: {
    onReady?: (event: YTPlayerEvent) => void;
    onStateChange?: (event: YTPlayerEvent) => void;
  };
};

type YTNamespace = {
  Player: new (el: HTMLElement | string, options: YTPlayerOptions) => YTPlayer;
  PlayerState: { ENDED: number; PLAYING: number; PAUSED: number };
};

declare global {
  // Augmenting the global Window requires `interface` (declaration merging) —
  // `type` cannot augment.
  // oxlint-disable-next-line consistent-type-definitions
  interface Window {
    YT?: YTNamespace;
    onYouTubeIframeAPIReady?: () => void;
  }
}

let readyPromise: Promise<YTNamespace> | null = null;

// Load the IFrame API once and resolve when the global `YT` is ready.
export function loadYouTube(): Promise<YTNamespace> {
  readyPromise ??= new Promise<YTNamespace>((resolve) => {
    if (window.YT?.Player) {
      resolve(window.YT);
      return;
    }
    const previous = window.onYouTubeIframeAPIReady;
    window.onYouTubeIframeAPIReady = () => {
      previous?.();
      if (window.YT) resolve(window.YT);
    };
    const tag = document.createElement("script");
    tag.src = "https://www.youtube.com/iframe_api";
    document.head.append(tag);
  });
  return readyPromise;
}

// Map a linear 0–100 slider to a perceptual (log) volume, scaled by the global
// volume. Mirrors the prototype's curve so loud videos don't dominate.
export function effectiveVolume(linear: number, globalVolume: number): number {
  const normalized = linear / 100;
  const log =
    normalized === 0 ? 0 : (Math.exp(normalized * 4) - 1) / (Math.exp(4) - 1);
  return Math.round(log * 100 * (globalVolume / 100));
}
