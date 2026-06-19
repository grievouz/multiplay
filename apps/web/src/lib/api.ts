import type { PlayMode } from "@multiplay/api/types";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { client } from "./orpc";

export const keys = {
  playlists: ["playlists"] as const,
  playlist: (id: string) => ["playlist", id] as const,
};

export function usePlaylists() {
  return useQuery({
    queryKey: keys.playlists,
    queryFn: () => client.playlists.list(),
  });
}

export function usePlaylist(id: string | null) {
  return useQuery({
    queryKey: keys.playlist(id ?? "_none_"),
    queryFn: () => client.playlists.get({ id: id ?? "" }),
    enabled: id != null,
  });
}

export function useCreatePlaylist() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (name: string) => client.playlists.create({ name }),
    onSuccess: () => qc.invalidateQueries({ queryKey: keys.playlists }),
  });
}

export function useRenamePlaylist() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (vars: { id: string; name: string }) =>
      client.playlists.rename(vars),
    onSuccess: (_data, vars) => {
      void qc.invalidateQueries({ queryKey: keys.playlists });
      void qc.invalidateQueries({ queryKey: keys.playlist(vars.id) });
    },
  });
}

export function useDeletePlaylist() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => client.playlists.remove({ id }),
    onSuccess: () => qc.invalidateQueries({ queryKey: keys.playlists }),
  });
}

export function useCreateCard() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (vars: { playlistId: string; name?: string }) =>
      client.cards.create(vars),
    onSuccess: (_data, vars) =>
      qc.invalidateQueries({ queryKey: keys.playlist(vars.playlistId) }),
  });
}

export function useRenameCard() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (vars: { id: string; name: string; playlistId: string }) =>
      client.cards.rename({ id: vars.id, name: vars.name }),
    onSuccess: (_data, vars) =>
      qc.invalidateQueries({ queryKey: keys.playlist(vars.playlistId) }),
  });
}

export function useSetPlayMode() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (vars: {
      id: string;
      playMode: PlayMode;
      playlistId: string;
    }) => client.cards.setPlayMode({ id: vars.id, playMode: vars.playMode }),
    onSuccess: (_data, vars) =>
      qc.invalidateQueries({ queryKey: keys.playlist(vars.playlistId) }),
  });
}

export function useRemoveCard() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (vars: { id: string; playlistId: string }) =>
      client.cards.remove({ id: vars.id }),
    onSuccess: (_data, vars) =>
      qc.invalidateQueries({ queryKey: keys.playlist(vars.playlistId) }),
  });
}

export function useAddVideo() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (vars: {
      cardId: string;
      url: string;
      startTime?: number;
      playlistId: string;
    }) =>
      client.videos.add({
        cardId: vars.cardId,
        url: vars.url,
        startTime: vars.startTime,
      }),
    onSuccess: (_data, vars) =>
      qc.invalidateQueries({ queryKey: keys.playlist(vars.playlistId) }),
  });
}

export function useRemoveVideo() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (vars: { id: string; playlistId: string }) =>
      client.videos.remove({ id: vars.id }),
    onSuccess: (_data, vars) =>
      qc.invalidateQueries({ queryKey: keys.playlist(vars.playlistId) }),
  });
}

export function useSetVolume() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (vars: { id: string; volume: number; playlistId: string }) =>
      client.videos.setVolume({ id: vars.id, volume: vars.volume }),
    onSuccess: (_data, vars) =>
      qc.invalidateQueries({ queryKey: keys.playlist(vars.playlistId) }),
  });
}
