import { useState } from "react";
import { Button } from "~/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from "~/components/ui/dialog";
import { Input } from "~/components/ui/input";
import { useAddVideo } from "~/lib/api";

type Props = {
  playlistId: string;
  cardId: string | null;
  onClose: () => void;
};

export function AddVideoDialog({ playlistId, cardId, onClose }: Props) {
  const [url, setUrl] = useState("");
  const [startTime, setStartTime] = useState("");
  const addVideo = useAddVideo();

  function submit() {
    if (!url.trim() || !cardId) return;
    const start = startTime ? Number.parseInt(startTime, 10) : undefined;
    addVideo.mutate(
      { cardId, url: url.trim(), startTime: start, playlistId },
      {
        onSuccess: () => {
          setUrl("");
          setStartTime("");
          onClose();
        },
      },
    );
  }

  return (
    <Dialog
      open={cardId != null}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
    >
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Add a video</DialogTitle>
        </DialogHeader>
        <div className="flex flex-col gap-3">
          <Input
            autoFocus
            placeholder="https://youtube.com/watch?v=…"
            value={url}
            onChange={(e) => setUrl(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") submit();
            }}
          />
          <Input
            type="number"
            min={0}
            placeholder="Start time in seconds (optional)"
            value={startTime}
            onChange={(e) => setStartTime(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") submit();
            }}
          />
          {addVideo.isError && (
            <p className="text-destructive text-xs">
              Couldn’t add that — check the URL.
            </p>
          )}
          <div className="flex justify-end gap-2">
            <Button variant="outline" onClick={onClose}>
              Cancel
            </Button>
            <Button
              onClick={submit}
              disabled={!url.trim() || addVideo.isPending}
            >
              Add
            </Button>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}
