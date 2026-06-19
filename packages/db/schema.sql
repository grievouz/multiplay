-- Single source of truth for the MySQL schema.
-- Apply changes: `pnpm --filter @multiplay/db apply` (runs atlas migrate + kysely codegen).
--
-- Domain: anonymous browser sessions own playlists; a playlist is a grid of
-- cards; each card is an independent YouTube player cycling its own videos.
-- Ordering within a parent is by `position` (ints, gaps allowed). Deletes
-- cascade down via FKs.

CREATE TABLE
  `sessions` (
    -- = the value stored in the `mp_session` cookie (a ULID minted server-side).
    `id` char(26) NOT NULL,
    `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
    `last_seen_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
    PRIMARY KEY (`id`)
  ) CHARSET utf8mb4 COLLATE utf8mb4_0900_ai_ci;

CREATE TABLE
  `playlists` (
    `id` char(26) NOT NULL,
    `session_id` char(26) NOT NULL,
    `name` varchar(255) NOT NULL DEFAULT '',
    `visibility` enum ('private', 'unlisted', 'public') NOT NULL DEFAULT 'private',
    -- Optional public handle for a future share-by-link feature; unique when set.
    `share_slug` varchar(32) NULL,
    `position` int NOT NULL DEFAULT 0,
    `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
    `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
    PRIMARY KEY (`id`),
    UNIQUE INDEX `uq_playlists_share_slug` (`share_slug`),
    -- Hot path: list a session's playlists ordered by position.
    INDEX `idx_playlists_session_position` (`session_id`, `position`),
    CONSTRAINT `fk_playlists_session` FOREIGN KEY (`session_id`) REFERENCES `sessions` (`id`) ON DELETE CASCADE
  ) CHARSET utf8mb4 COLLATE utf8mb4_0900_ai_ci;

CREATE TABLE
  `cards` (
    `id` char(26) NOT NULL,
    `playlist_id` char(26) NOT NULL,
    `name` varchar(255) NOT NULL DEFAULT '',
    `play_mode` enum ('order', 'random') NOT NULL DEFAULT 'order',
    `position` int NOT NULL DEFAULT 0,
    `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
    `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
    PRIMARY KEY (`id`),
    INDEX `idx_cards_playlist_position` (`playlist_id`, `position`),
    CONSTRAINT `fk_cards_playlist` FOREIGN KEY (`playlist_id`) REFERENCES `playlists` (`id`) ON DELETE CASCADE
  ) CHARSET utf8mb4 COLLATE utf8mb4_0900_ai_ci;

CREATE TABLE
  `videos` (
    `id` char(26) NOT NULL,
    `card_id` char(26) NOT NULL,
    `youtube_id` varchar(20) NOT NULL,
    `url` varchar(512) NOT NULL,
    `title` varchar(512) NOT NULL DEFAULT '',
    -- Seconds into the video to start playback at.
    `start_time` int NOT NULL DEFAULT 0,
    -- Per-video volume 0–100 (a linear value; the client applies a log curve).
    `volume` int NOT NULL DEFAULT 50,
    `position` int NOT NULL DEFAULT 0,
    `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
    `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
    PRIMARY KEY (`id`),
    INDEX `idx_videos_card_position` (`card_id`, `position`),
    CONSTRAINT `fk_videos_card` FOREIGN KEY (`card_id`) REFERENCES `cards` (`id`) ON DELETE CASCADE
  ) CHARSET utf8mb4 COLLATE utf8mb4_0900_ai_ci;
