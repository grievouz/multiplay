-- Single source of truth for the MySQL schema.
-- Apply changes: `pnpm --filter @multiplay/db apply` (runs atlas migrate + kysely codegen).

CREATE TABLE
  `scrape_targets` (
    `id` char(26) NOT NULL,
    `url` varchar(768) NOT NULL,
    `last_scraped_at` datetime NULL,
    `last_status` smallint NULL,
    `next_due_at` datetime NULL,
    -- consecutive transient failures; drives capped-exponential backoff in the
    -- worker. Reset to 0 on a 2xx/3xx; left untouched on systemic (403/429/
    -- challenge) failures. Read on the already-claimed PK row, so not indexed.
    `fail_count` int NOT NULL DEFAULT 0,
    `claim_token` char(26) NULL,
    `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
    `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
    PRIMARY KEY (`id`),
    UNIQUE INDEX `uq_scrape_targets_url` (`url`),
    -- Hot path: claim query reads (claim_token IS NULL AND next_due_at <= NOW())
    -- ordered by next_due_at ASC. Leading claim_token lets the planner seek to
    -- the NULL block; next_due_at serves the range filter + order-by without a
    -- filesort. Also covers boot-time `WHERE claim_token IS NOT NULL`.
    INDEX `idx_claim_due` (`claim_token`, `next_due_at`)
  ) CHARSET utf8mb4 COLLATE utf8mb4_0900_ai_ci;

CREATE TABLE
  `scrapes` (
    `id` char(26) NOT NULL,
    `target_id` char(26) NOT NULL,
    `http_status` smallint NULL,
    `final_url` varchar(768) NULL,
    `response_headers` json NULL,
    `content_hash` char(64) NULL,
    `content_type` varchar(255) NULL,
    `byte_size` int NULL,
    `error` text NULL,
    `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (`id`),
    INDEX `idx_scrapes_target_id_created_at` (`target_id`, `created_at`),
    INDEX `idx_scrapes_created_at` (`created_at`)
  ) CHARSET utf8mb4 COLLATE utf8mb4_0900_ai_ci;
