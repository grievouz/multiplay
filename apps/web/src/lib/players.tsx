import {
  createContext,
  type ReactNode,
  useContext,
  useMemo,
  useRef,
} from "react";

export type PlayerControls = {
  play(): void;
  pause(): void;
  reset(): void;
};

type PlayersApi = {
  register(id: string, controls: PlayerControls): () => void;
  playAll(): void;
  pauseAll(): void;
  resetAll(): void;
};

const PlayersContext = createContext<PlayersApi | null>(null);

// A tiny registry so the global control bar can drive every card's player
// without prop-drilling refs through the grid.
export function PlayersProvider({ children }: { children: ReactNode }) {
  const registry = useRef(new Map<string, PlayerControls>());
  const api = useMemo<PlayersApi>(
    () => ({
      register(id, controls) {
        registry.current.set(id, controls);
        return () => {
          registry.current.delete(id);
        };
      },
      playAll() {
        for (const c of registry.current.values()) c.play();
      },
      pauseAll() {
        for (const c of registry.current.values()) c.pause();
      },
      resetAll() {
        for (const c of registry.current.values()) c.reset();
      },
    }),
    [],
  );
  return (
    <PlayersContext.Provider value={api}>{children}</PlayersContext.Provider>
  );
}

export function usePlayers(): PlayersApi {
  const api = useContext(PlayersContext);
  if (!api) throw new Error("usePlayers must be used within a PlayersProvider");
  return api;
}
