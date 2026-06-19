import { Pause, Play, Plus, RotateCcw, Volume2 } from "lucide-react";
import { useEffect, useState } from "react";
import { Button } from "~/components/ui/button";
import { Slider } from "~/components/ui/slider";
import { useCreateCard, usePlaylist, useRenamePlaylist } from "~/lib/api";
import { PlayersProvider, usePlayers } from "~/lib/players";
import { AddVideoDialog } from "./AddVideoDialog";
import { PlayerCard } from "./PlayerCard";

const GLOBAL_VOLUME_KEY = "multiplay:global-volume";

export function PlaylistView({ playlistId }: { playlistId: string }) {
  const { data: playlist, isLoading } = usePlaylist(playlistId);
  const createCard = useCreateCard();
  const renamePlaylist = useRenamePlaylist();
  const [addTarget, setAddTarget] = useState<string | null>(null);
  const [globalVolume, setGlobalVolume] = useState(() => {
    const saved = localStorage.getItem(GLOBAL_VOLUME_KEY);
    return saved ? Number(saved) : 100;
  });

  useEffect(() => {
    localStorage.setItem(GLOBAL_VOLUME_KEY, String(globalVolume));
  }, [globalVolume]);

  if (isLoading || !playlist) {
    return (
      <div className="text-muted-foreground flex h-full items-center justify-center text-sm">
        Loading…
      </div>
    );
  }

  const cards = playlist.cards;

  return (
    <PlayersProvider>
      <div className="p-6 pb-28">
        <input
          key={playlist.id}
          defaultValue={playlist.name}
          placeholder="Playlist name…"
          onBlur={(e) => {
            if (e.target.value !== playlist.name) {
              renamePlaylist.mutate({ id: playlist.id, name: e.target.value });
            }
          }}
          className="placeholder:text-muted-foreground mb-6 w-full bg-transparent text-2xl font-bold outline-none"
        />

        <Button
          className="mb-6"
          onClick={() => createCard.mutate({ playlistId })}
        >
          <Plus className="size-4" /> Add card
        </Button>

        {cards.length === 0 ? (
          <div className="border-border text-muted-foreground rounded-xl border border-dashed p-16 text-center text-sm">
            Add a card, then drop YouTube videos into it.
          </div>
        ) : (
          <div className="grid grid-cols-1 gap-4 md:grid-cols-2 xl:grid-cols-3">
            {cards.map((card) => (
              <PlayerCard
                key={card.id}
                card={card}
                playlistId={playlistId}
                globalVolume={globalVolume}
                onAddVideo={setAddTarget}
              />
            ))}
          </div>
        )}
      </div>

      {cards.length > 0 && (
        <GlobalBar globalVolume={globalVolume} onVolume={setGlobalVolume} />
      )}

      <AddVideoDialog
        playlistId={playlistId}
        cardId={addTarget}
        onClose={() => setAddTarget(null)}
      />
    </PlayersProvider>
  );
}

function GlobalBar({
  globalVolume,
  onVolume,
}: {
  globalVolume: number;
  onVolume: (v: number) => void;
}) {
  const players = usePlayers();
  return (
    <div className="fixed bottom-6 left-1/2 z-40 -translate-x-1/2">
      <div className="border-border bg-card/95 flex items-center gap-4 rounded-full border px-6 py-3 shadow-lg backdrop-blur-md">
        <div className="flex items-center gap-1">
          <Button
            variant="ghost"
            size="icon"
            onClick={() => players.playAll()}
            aria-label="Play all"
          >
            <Play className="size-5" />
          </Button>
          <Button
            variant="ghost"
            size="icon"
            onClick={() => players.pauseAll()}
            aria-label="Pause all"
          >
            <Pause className="size-5" />
          </Button>
          <Button
            variant="ghost"
            size="icon"
            onClick={() => players.resetAll()}
            aria-label="Reset all"
          >
            <RotateCcw className="size-4" />
          </Button>
        </div>
        <div className="bg-border h-6 w-px" />
        <div className="flex min-w-[140px] items-center gap-2">
          <Volume2 className="text-muted-foreground size-4 shrink-0" />
          <Slider
            value={[globalVolume]}
            max={100}
            step={1}
            className="w-24"
            onValueChange={([v]) => onVolume(v)}
          />
          <span className="text-muted-foreground w-8 text-right text-xs">
            {globalVolume}%
          </span>
        </div>
      </div>
    </div>
  );
}
