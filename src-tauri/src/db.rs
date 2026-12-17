//! Local storage of the messages the user chose to check.

use crate::gemini::Change;
use rusqlite::{params, Connection};
use std::path::Path;

pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         CREATE TABLE IF NOT EXISTS entries (
             id            INTEGER PRIMARY KEY,
             created_at    TEXT NOT NULL DEFAULT (datetime('now')),
             original      TEXT NOT NULL,
             improved      TEXT NOT NULL,
             word_count    INTEGER NOT NULL,
             edit_distance INTEGER NOT NULL,
             action        TEXT
         );
         CREATE TABLE IF NOT EXISTS changes (
             id          INTEGER PRIMARY KEY,
             entry_id    INTEGER NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
             type        TEXT NOT NULL,
             category    TEXT NOT NULL,
             original    TEXT NOT NULL,
             replacement TEXT NOT NULL,
             reason      TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS changes_entry ON changes(entry_id);",
    )?;
    Ok(conn)
}

pub fn insert_entry(conn: &mut Connection, original: &str, improved: &str, changes: &[Change]) -> rusqlite::Result<i64> {
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO entries (original, improved, word_count, edit_distance) VALUES (?1, ?2, ?3, ?4)",
        params![
            original,
            improved,
            original.split_whitespace().count() as i64,
            word_edit_distance(original, improved) as i64
        ],
    )?;
    let id = tx.last_insert_rowid();
    for c in changes {
        tx.execute(
            "INSERT INTO changes (entry_id, type, category, original, replacement, reason) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, c.kind, c.category, c.original, c.replacement, c.reason],
        )?;
    }
    tx.commit()?;
    Ok(id)
}

pub fn set_action(conn: &Connection, id: i64, action: &str) -> rusqlite::Result<()> {
    conn.execute("UPDATE entries SET action = ?1 WHERE id = ?2", params![action, id])?;
    Ok(())
}

pub fn count(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("SELECT COUNT(*) FROM entries", [], |r| r.get(0))
}

pub fn delete_all(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch("DELETE FROM changes; DELETE FROM entries; VACUUM;")
}

/// Number of words inserted, deleted or replaced to turn `a` into `b`.
pub fn word_edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<&str> = a.split_whitespace().collect();
    let b: Vec<&str> = b.split_whitespace().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, wa) in a.iter().enumerate() {
        let mut cur = vec![i + 1];
        for (j, wb) in b.iter().enumerate() {
            let cost = if wa == wb { 0 } else { 1 };
            cur.push((prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_distance() {
        assert_eq!(word_edit_distance("I has a apple", "I have an apple"), 2);
        assert_eq!(word_edit_distance("same text", "same text"), 0);
        assert_eq!(word_edit_distance("", "two words"), 2);
    }

    #[test]
    fn stores_and_deletes() {
        let mut conn = open(Path::new(":memory:")).unwrap();
        let changes = vec![Change {
            kind: "fix".into(),
            category: "agreement".into(),
            original: "has".into(),
            replacement: "have".into(),
            reason: "Use 'have' with 'I'.".into(),
        }];
        let id = insert_entry(&mut conn, "I has it", "I have it", &changes).unwrap();
        set_action(&conn, id, "copy").unwrap();
        assert_eq!(count(&conn).unwrap(), 1);
        delete_all(&conn).unwrap();
        assert_eq!(count(&conn).unwrap(), 0);
    }
}
