//! Timestamp helper mirroring the Node backend's `nowIso()`
//! (`new Date().toISOString()`), e.g. `2026-11-13T17:12:44.192Z`.
//!
//! Produced via SQLite's own clock so the format (ISO-8601 UTC, millisecond
//! precision, trailing `Z`) matches byte-for-byte and no date-math crate is
//! needed.

use rusqlite::Connection;

pub fn now_iso(conn: &Connection) -> rusqlite::Result<String> {
    conn.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |r| r.get(0))
}
