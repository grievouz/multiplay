import { useEffect, useState } from "react";
import { PlaylistView } from "~/components/PlaylistView";
import { Sidebar } from "~/components/Sidebar";
import { usePlaylists } from "~/lib/api";

export function App() {
  const { data: playlists } = usePlaylists();
  const [activeId, setActiveId] = useState<string | null>(null);
  const [isDark, setIsDark] = useState(() => {
    const saved = localStorage.getItem("multiplay:theme");
    return saved ? saved === "dark" : true;
  });

  useEffect(() => {
    document.documentElement.classList.toggle("dark", isDark);
    localStorage.setItem("multiplay:theme", isDark ? "dark" : "light");
  }, [isDark]);

  // Default to the first playlist once they load.
  useEffect(() => {
    if (activeId == null && playlists && playlists.length > 0) {
      setActiveId(playlists[0].id);
    }
  }, [activeId, playlists]);

  return (
    <div className="flex h-screen overflow-hidden">
      <Sidebar
        activeId={activeId}
        onSelect={setActiveId}
        isDark={isDark}
        onToggleTheme={() => setIsDark((d) => !d)}
      />
      <main className="flex-1 overflow-y-auto">
        {activeId ? <PlaylistView playlistId={activeId} /> : <EmptyState />}
      </main>
    </div>
  );
}

function EmptyState() {
  return (
    <div className="flex h-full items-center justify-center">
      <div className="text-muted-foreground max-w-xs text-center text-sm">
        <p className="text-foreground mb-1 text-base font-medium">
          Welcome to multiplay
        </p>
        Create a playlist in the sidebar to start layering YouTube videos.
      </div>
    </div>
  );
}
