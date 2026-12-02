-- Phase 0: only what the PoC writes. Further tables arrive with their modules (spec §6).
CREATE TABLE game_sessions (
    id                    INTEGER PRIMARY KEY,
    source                TEXT    NOT NULL CHECK (source IN ('GCC', 'EXTERNAL')),
    pid                   INTEGER NOT NULL,
    -- Windows FILETIME (100 ns since 1601-01-01 UTC); part of process identity with pid + path.
    process_created_at    INTEGER,
    exe_path              TEXT,
    started_at_utc_ms     INTEGER NOT NULL,
    ended_at_utc_ms       INTEGER,
    -- Monotonic elapsed time measured by GCC; independent of wall-clock changes.
    duration_ms           INTEGER,
    status                TEXT    NOT NULL CHECK (status IN ('RUNNING', 'COMPLETED', 'INTERRUPTED'))
);
CREATE INDEX idx_game_sessions_started ON game_sessions (started_at_utc_ms);
