import type { Card } from "@multiplay/api/types";
import {
  ListOrdered,
  Pause,
  Play,
  Plus,
  RotateCcw,
  Shuffle,
  SkipForward,
  Volume2,
  X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Button } from "~/components/ui/button";
import { Slider } from "~/components/ui/slider";
import {
  useRemoveCard,
  useRemoveVideo,
  useRenameCard,
  useSetPlayMode,
  useSetVolume,
} from "~/lib/api";
import { usePlayers } from "~/lib/players";
import { cn } from "~/lib/utils";
import { effectiveVolume, loadYouTube, type YTPlayer } from "~/lib/youtube";

type Props = {
  card: Card;
  playlistId: string;
  globalVolume: number;
  onAddVideo: (cardId: string) => void;
};

export function PlayerCard({
  card,
  playlistId,
  globalVolume,
  onAddVideo,
}: Props) {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const playerRef = useRef<YTPlayer | null>(null);
  const [currentIndex, setCurrentIndex] = useState(0);
  const [volume, setVolume] = useState(card.videos[0]?.volume ?? 50);

  const players = usePlayers();
  const renameCard = useRenameCard();
  const setPlayMode = useSetPlayMode();
  const removeCard = useRemoveCard();
  const removeVideo = useRemoveVideo();
  const setVolumeMut = useSetVolume();

  const videos = card.videos;
  const current = videos[currentIndex] ?? videos[0];

  // Latest values for the YT event callbacks (which capture a stale closure).
  const stateRef = useRef({
    videos,
    currentIndex,
    playMode: card.playMode,
    globalVolume,
  });
  stateRef.current = {
    videos,
    currentIndex,
    playMode: card.playMode,
    globalVolume,
  };

  // Create the player once for this card (it is keyed by card.id in the grid).
  useEffect(() => {
    let cancelled = false;
    void loadYouTube().then((YT) => {
      if (cancelled || !hostRef.current || playerRef.current) return;
      const first = stateRef.current.videos[stateRef.current.currentIndex];
      if (!first) return;
      playerRef.current = new YT.Player(hostRef.current, {
        width: "100%",
        height: "100%",
        host: "https://www.youtube-nocookie.com",
        videoId: first.youtubeId,
        playerVars: {
          start: first.startTime,
          controls: 1,
          rel: 0,
          modestbranding: 1,
        },
        events: {
          onReady: (event) =>
            event.target.setVolume(
              effectiveVolume(first.volume, stateRef.current.globalVolume),
            ),
          onStateChange: (event) => {
            if (event.data !== YT.PlayerState.ENDED) return;
            const st = stateRef.current;
            if (st.videos.length === 0 || !playerRef.current) return;
            const next =
              st.videos.length <= 1
                ? st.currentIndex
                : st.playMode === "random"
                  ? Math.floor(Math.random() * st.videos.length)
                  : (st.currentIndex + 1) % st.videos.length;
            const video = st.videos[next];
            if (!video) return;
            setCurrentIndex(next);
            playerRef.current.loadVideoById({
              videoId: video.youtubeId,
              startSeconds: video.startTime,
            });
            const vol = effectiveVolume(video.volume, st.globalVolume);
            window.setTimeout(() => playerRef.current?.setVolume(vol), 150);
          },
        },
      });
    });
    return () => {
      cancelled = true;
      playerRef.current?.destroy();
      playerRef.current = null;
    };
  }, []);

  // Expose play/pause/reset to the global control bar.
  useEffect(() => {
    return players.register(card.id, {
      play: () => playerRef.current?.playVideo(),
      pause: () => playerRef.current?.pauseVideo(),
      reset: () => {
        const v = stateRef.current.videos[stateRef.current.currentIndex];
        if (v) playerRef.current?.seekTo(v.startTime, true);
      },
    });
  }, [players, card.id]);

  // Re-apply volume when the current video or global volume changes.
  useEffect(() => {
    if (current && playerRef.current) {
      playerRef.current.setVolume(
        effectiveVolume(current.volume, globalVolume),
      );
    }
    setVolume(current?.volume ?? 50);
  }, [current, globalVolume]);

  // Clamp the index if videos were removed.
  useEffect(() => {
    if (currentIndex >= videos.length && videos.length > 0) {
      setCurrentIndex(videos.length - 1);
    }
  }, [videos.length, currentIndex]);

  function playAt(index: number) {
    const video = videos[index];
    if (!video || !playerRef.current) return;
    setCurrentIndex(index);
    playerRef.current.loadVideoById({
      videoId: video.youtubeId,
      startSeconds: video.startTime,
    });
    const vol = effectiveVolume(video.volume, globalVolume);
    window.setTimeout(() => playerRef.current?.setVolume(vol), 150);
  }

  return (
    <div className="border-border bg-card overflow-hidden rounded-xl border">
      <div className="bg-secondary relative aspect-video">
        <div ref={hostRef} className="size-full" />
        <Button
          variant="ghost"
          size="icon-sm"
          className="bg-background/80 hover:bg-destructive absolute top-2 right-2 hover:text-white"
          onClick={() => removeCard.mutate({ id: card.id, playlistId })}
          aria-label="Remove card"
        >
          <X className="size-4" />
        </Button>
      </div>

      <div className="flex flex-col gap-3 p-4">
        <input
          key={card.id}
          defaultValue={card.name}
          placeholder="Card name…"
          onBlur={(e) => {
            if (e.target.value !== card.name) {
              renameCard.mutate({
                id: card.id,
                name: e.target.value,
                playlistId,
              });
            }
          }}
          className="placeholder:text-muted-foreground w-full bg-transparent text-sm font-medium outline-none"
        />

        <div className="text-muted-foreground flex items-center justify-between text-xs">
          <span className="truncate pr-2">
            {current?.title ?? "No videos yet"}
          </span>
          {videos.length > 0 && (
            <span className="shrink-0">
              {currentIndex + 1}/{videos.length}
            </span>
          )}
        </div>

        <div className="flex items-center justify-between">
          <div className="flex items-center gap-1">
            <Button
              variant="ghost"
              size="icon-sm"
              onClick={() => playerRef.current?.playVideo()}
              aria-label="Play"
            >
              <Play className="size-4" />
            </Button>
            <Button
              variant="ghost"
              size="icon-sm"
              onClick={() => playerRef.current?.pauseVideo()}
              aria-label="Pause"
            >
              <Pause className="size-4" />
            </Button>
            <Button
              variant="ghost"
              size="icon-sm"
              onClick={() => {
                if (current) playerRef.current?.seekTo(current.startTime, true);
              }}
              aria-label="Reset"
            >
              <RotateCcw className="size-4" />
            </Button>
            {videos.length > 1 && (
              <Button
                variant="ghost"
                size="icon-sm"
                onClick={() => playAt((currentIndex + 1) % videos.length)}
                aria-label="Next"
              >
                <SkipForward className="size-4" />
              </Button>
            )}
          </div>

          <div className="bg-secondary flex items-center gap-0.5 rounded-md p-0.5">
            <Button
              variant="ghost"
              size="icon-sm"
              className={cn(
                "size-7",
                card.playMode === "order" && "bg-accent text-accent-foreground",
              )}
              onClick={() =>
                setPlayMode.mutate({
                  id: card.id,
                  playMode: "order",
                  playlistId,
                })
              }
              aria-label="Play in order"
            >
              <ListOrdered className="size-3.5" />
            </Button>
            <Button
              variant="ghost"
              size="icon-sm"
              className={cn(
                "size-7",
                card.playMode === "random" &&
                  "bg-accent text-accent-foreground",
              )}
              onClick={() =>
                setPlayMode.mutate({
                  id: card.id,
                  playMode: "random",
                  playlistId,
                })
              }
              aria-label="Shuffle"
            >
              <Shuffle className="size-3.5" />
            </Button>
          </div>
        </div>

        {current && (
          <div className="flex items-center gap-3">
            <Volume2 className="text-muted-foreground size-4 shrink-0" />
            <Slider
              value={[volume]}
              max={100}
              step={1}
              className="flex-1"
              onValueChange={([v]) => {
                setVolume(v);
                playerRef.current?.setVolume(effectiveVolume(v, globalVolume));
              }}
              onValueCommit={([v]) => {
                if (current) {
                  setVolumeMut.mutate({
                    id: current.id,
                    volume: v,
                    playlistId,
                  });
                }
              }}
            />
            <span className="text-muted-foreground w-8 text-right text-xs">
              {volume}%
            </span>
          </div>
        )}

        <div className="border-border border-t pt-3">
          <div className="flex max-h-24 flex-col gap-0.5 overflow-y-auto">
            {videos.map((video, index) => (
              <button
                type="button"
                key={video.id}
                onClick={() => playAt(index)}
                className={cn(
                  "group flex items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm transition-colors",
                  index === currentIndex
                    ? "bg-accent text-accent-foreground"
                    : "hover:bg-secondary",
                )}
              >
                <span className="w-4 text-xs opacity-60">{index + 1}</span>
                <span className="flex-1 truncate">{video.title}</span>
                <Button
                  variant="ghost"
                  size="icon-sm"
                  className="size-5 opacity-0 group-hover:opacity-100"
                  onClick={(e) => {
                    e.stopPropagation();
                    removeVideo.mutate({ id: video.id, playlistId });
                  }}
                  aria-label="Remove video"
                >
                  <X className="size-3" />
                </Button>
              </button>
            ))}
          </div>
          <Button
            variant="ghost"
            size="sm"
            className="text-muted-foreground mt-2 h-7 w-full text-xs"
            onClick={() => onAddVideo(card.id)}
          >
            <Plus className="size-3" /> Add video
          </Button>
        </div>
      </div>
    </div>
  );
}
