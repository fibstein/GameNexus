//! SQLite persistence (spec §6): migrations via `PRAGMA user_version`, foreign keys, WAL.

use rusqlite::{Connection, params};
use serde::Serialize;
use std::path::Path;

const MIGRATIONS: &[&str] = &[include_str!("../migrations/0001_initial.sql")];

pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    let mut conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    configure_and_migrate(&mut conn)?;
    Ok(conn)
}

#[cfg(test)]
pub fn open_in_memory() -> rusqlite::Result<Connection> {
    let mut conn = Connection::open_in_memory()?;
    configure_and_migrate(&mut conn)?;
    Ok(conn)
}

fn configure_and_migrate(conn: &mut Connection) -> rusqlite::Result<()> {
    conn.pragma_update(None, "foreign_keys", "ON")?;
    let current = schema_version(conn)?;
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(current) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (index + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}

pub fn schema_version(conn: &Connection) -> rusqlite::Result<usize> {
    conn.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
        .map(|v| v.max(0) as usize)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRecord {
    pub id: i64,
    pub source: String,
    pub pid: u32,
    pub process_created_at: Option<u64>,
    pub exe_path: Option<String>,
    pub started_at_utc_ms: i64,
    pub ended_at_utc_ms: Option<i64>,
    pub duration_ms: Option<i64>,
    pub status: String,
}

pub struct NewCompletedSession<'a> {
    pub source: &'a str,
    pub pid: u32,
    pub process_created_at: Option<u64>,
    pub exe_path: Option<&'a str>,
    pub started_at_utc_ms: i64,
    pub ended_at_utc_ms: i64,
    pub duration_ms: i64,
}

pub fn insert_completed_session(
    conn: &Connection,
    s: &NewCompletedSession,
) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO game_sessions (source, pid, process_created_at, exe_path, started_at_utc_ms,
                                    ended_at_utc_ms, duration_ms, status)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'COMPLETED')",
        params![
            s.source,
            s.pid,
            s.process_created_at.map(|v| v as i64),
            s.exe_path,
            s.started_at_utc_ms,
            s.ended_at_utc_ms,
            s.duration_ms
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn list_sessions(conn: &Connection, limit: u32) -> rusqlite::Result<Vec<SessionRecord>> {
    let mut stmt = conn.prepare(
        "SELECT id, source, pid, process_created_at, exe_path, started_at_utc_ms, ended_at_utc_ms,
                duration_ms, status
         FROM game_sessions ORDER BY id DESC LIMIT ?1",
    )?;
    stmt.query_map([limit], |r| {
        Ok(SessionRecord {
            id: r.get(0)?,
            source: r.get(1)?,
            pid: r.get(2)?,
            process_created_at: r.get::<_, Option<i64>>(3)?.map(|v| v as u64),
            exe_path: r.get(4)?,
            started_at_utc_ms: r.get(5)?,
            ended_at_utc_ms: r.get(6)?,
            duration_ms: r.get(7)?,
            status: r.get(8)?,
        })
    })?
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_once_and_round_trips_a_session() {
        let conn = open_in_memory().unwrap();
        assert_eq!(schema_version(&conn).unwrap(), MIGRATIONS.len());
        let fk: i64 = conn
            .pragma_query_value(None, "foreign_keys", |r| r.get(0))
            .unwrap();
        assert_eq!(fk, 1);

        let id = insert_completed_session(
            &conn,
            &NewCompletedSession {
                source: "GCC",
                pid: 4242,
                process_created_at: Some(133_000_000_000_000_000),
                exe_path: Some(r"C:\Games\Fixture\game.exe"),
                started_at_utc_ms: 1_700_000_000_000,
                ended_at_utc_ms: 1_700_000_005_000,
                duration_ms: 5_000,
            },
        )
        .unwrap();
        let rows = list_sessions(&conn, 10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, id);
        assert_eq!(rows[0].process_created_at, Some(133_000_000_000_000_000));
        assert_eq!(rows[0].status, "COMPLETED");
    }

    #[test]
    fn reopening_file_database_does_not_rerun_migrations() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gcc.db");
        drop(open(&path).unwrap());
        let conn = open(&path).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), MIGRATIONS.len());
        let mode: String = conn
            .pragma_query_value(None, "journal_mode", |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
    }

    #[test]
    fn rejects_invalid_source() {
        let conn = open_in_memory().unwrap();
        let err = conn.execute(
            "INSERT INTO game_sessions (source, pid, started_at_utc_ms, status) VALUES ('X', 1, 0, 'RUNNING')",
            [],
        );
        assert!(err.is_err());
    }
}
