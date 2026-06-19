import { Moon, Plus, Sun, X } from "lucide-react";
import { Button } from "~/components/ui/button";
import { useCreatePlaylist, useDeletePlaylist, usePlaylists } from "~/lib/api";
import { cn } from "~/lib/utils";

type Props = {
  activeId: string | null;
  onSelect: (id: string) => void;
  isDark: boolean;
  onToggleTheme: () => void;
};

export function Sidebar({ activeId, onSelect, isDark, onToggleTheme }: Props) {
  const { data: playlists = [] } = usePlaylists();
  const createPlaylist = useCreatePlaylist();
  const deletePlaylist = useDeletePlaylist();

  return (
    <aside className="bg-sidebar border-border flex w-64 shrink-0 flex-col border-r">
      <div className="border-border border-b p-4">
        <h1 className="text-lg font-semibold">multiplay</h1>
        <p className="text-muted-foreground text-xs">many videos, at once</p>
      </div>

      <div className="flex-1 overflow-y-auto p-3">
        <div className="mb-2 flex items-center justify-between">
          <span className="text-muted-foreground text-xs font-medium tracking-wider uppercase">
            Playlists
          </span>
          <Button
            variant="ghost"
            size="icon-sm"
            onClick={() =>
              createPlaylist.mutate("", { onSuccess: (pl) => onSelect(pl.id) })
            }
            aria-label="New playlist"
          >
            <Plus className="size-4" />
          </Button>
        </div>

        <div className="flex flex-col gap-1">
          {playlists.map((pl) => (
            <button
              type="button"
              key={pl.id}
              onClick={() => onSelect(pl.id)}
              className={cn(
                "group flex items-center gap-2 rounded-lg px-3 py-2 text-left text-sm transition-colors",
                activeId === pl.id
                  ? "bg-accent text-accent-foreground"
                  : "hover:bg-secondary",
              )}
            >
              <span className="flex-1 truncate">{pl.name || "Untitled"}</span>
              <Button
                variant="ghost"
                size="icon-sm"
                className="size-5 opacity-0 group-hover:opacity-100"
                onClick={(e) => {
                  e.stopPropagation();
                  deletePlaylist.mutate(pl.id);
                }}
                aria-label="Delete playlist"
              >
                <X className="size-3" />
              </Button>
            </button>
          ))}
          {playlists.length === 0 && (
            <p className="text-muted-foreground py-4 text-center text-xs">
              No playlists yet
            </p>
          )}
        </div>
      </div>

      <div className="border-border border-t p-3">
        <Button
          variant="ghost"
          size="sm"
          className="text-muted-foreground w-full justify-start gap-2"
          onClick={onToggleTheme}
        >
          {isDark ? <Sun className="size-4" /> : <Moon className="size-4" />}
          {isDark ? "Light mode" : "Dark mode"}
        </Button>
      </div>
    </aside>
  );
}
