-- A visitor (anonymous cookie id) owns mixes. A mix holds players that play at
-- the same time, and each player works through its own queue of videos.

CREATE TABLE mixes (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    owner_id TEXT    NOT NULL,
    name     TEXT    NOT NULL
) STRICT;

CREATE INDEX mixes_owner ON mixes (owner_id);

CREATE TABLE players (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    mix_id  INTEGER NOT NULL REFERENCES mixes (id) ON DELETE CASCADE,
    name    TEXT    NOT NULL,
    shuffle INTEGER NOT NULL DEFAULT 0 CHECK (shuffle IN (0, 1))
) STRICT;

CREATE INDEX players_mix ON players (mix_id);

CREATE TABLE videos (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    player_id     INTEGER NOT NULL REFERENCES players (id) ON DELETE CASCADE,
    youtube_id    TEXT    NOT NULL,
    title         TEXT    NOT NULL,
    volume        INTEGER NOT NULL DEFAULT 50 CHECK (volume BETWEEN 0 AND 100),
    -- The part of the video to play. No end means "until it is over".
    start_secs    INTEGER NOT NULL DEFAULT 0 CHECK (start_secs >= 0),
    end_secs      INTEGER CHECK (end_secs > start_secs),
    -- Only the embedded player knows this, so it is filled in on first play.
    duration_secs INTEGER CHECK (duration_secs > 0)
) STRICT;

CREATE INDEX videos_player ON videos (player_id);
