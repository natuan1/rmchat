// Worker thread sở hữu SQLite: ghi lịch sử tin.
// Thông tin điều hướng (js id / thread key) đi kèm thông báo lúc đăng, không cần tra ngược.

use rusqlite::{params, Connection};
use std::sync::mpsc::{Receiver, Sender};

#[derive(Debug, Clone, serde::Serialize)]
pub struct Entry {
    pub seq: i64,
    pub account: u32,
    pub service: String,
    pub time: i64,
    pub sender: String,
    pub body: String,
    pub kind: String,
    pub ref_id: String,
}

#[derive(Debug)]
pub enum DbCmd {
    Insert {
        account: u32,
        service: String,
        sender: String,
        body: String,
        kind: &'static str,
        ref_id: String,
    },
    MarkRead {
        account: u32,
    },
    Prune {
        keep_days: i64,
    },
    MarkSeq {
        seq: i64,
    },
    /// Danh sách thông báo gần đây (trả qua oneshot channel).
    Recent {
        limit: i64,
        resp: std::sync::mpsc::SyncSender<Vec<Entry>>,
    },
    /// Số liệu lưu trữ: (số entries, số đã đọc) trả qua oneshot.
    Counts {
        resp: std::sync::mpsc::SyncSender<(i64, i64)>,
    },
    ClearAll,
    ClearAccount {
        account: u32,
    },
}

pub struct DbHandle {
    pub tx: Sender<DbCmd>,
}

/// Cắt hộp thư: xoá bản ghi quá N ngày.
fn prune(db: &Connection, keep_days: i64) {
    if keep_days > 0 {
        let cutoff = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64 - keep_days * 86_400_000)
            .unwrap_or(0);
        let _ = db.execute("DELETE FROM entries WHERE time < ?1", params![cutoff]);
    }
}

impl DbHandle {
    pub fn spawn() -> DbHandle {
        let dir = directories::ProjectDirs::from("", "", "rmchat").expect("thư mục dữ liệu");
        let data = dir.data_dir();
        std::fs::create_dir_all(data).ok();
        let path = data.join("history.db");
        let (tx, rx): (Sender<DbCmd>, Receiver<DbCmd>) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("history".into())
            .spawn(move || {
                if let Err(e) = run(&path, &rx) {
                    eprintln!("[history] lỗi: {e}");
                }
            })
            .expect("không dựng được thread history");
        DbHandle { tx }
    }
}

fn run(path: &std::path::PathBuf, rx: &Receiver<DbCmd>) -> rusqlite::Result<()> {
    let db = Connection::open(path)?;
    db.pragma_update(None, "journal_mode", "WAL")?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS entries (
            seq INTEGER PRIMARY KEY AUTOINCREMENT,
            account INTEGER NOT NULL,
            service TEXT,
            time INTEGER NOT NULL,
            sender TEXT,
            body TEXT,
            kind TEXT,
            ref_id TEXT,
            is_read INTEGER DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS entries_account_time ON entries(account, time);
        CREATE INDEX IF NOT EXISTS entries_account_read ON entries(account, is_read);
        CREATE INDEX IF NOT EXISTS entries_time ON entries(time);",
    )?;
    while let Ok(cmd) = rx.recv() {
        match cmd {
            DbCmd::Recent { limit, resp } => {
                let stmt = db.prepare(
                    "SELECT seq, account, service, time, sender, body, kind, ref_id, is_read
                     FROM entries ORDER BY seq DESC LIMIT ?1",
                );
                let mut out = Vec::new();
                if let Ok(mut stmt) = stmt {
                    let rows = stmt.query_map(params![limit], |row| {
                        Ok(Entry {
                            seq: row.get(0)?,
                            account: row.get::<_, i64>(1)? as u32,
                            service: row.get(2)?,
                            time: row.get(3)?,
                            sender: row.get(4)?,
                            body: row.get(5)?,
                            kind: row.get(6)?,
                            ref_id: row.get(7)?,
                        })
                    });
                    if let Ok(rows) = rows {
                        for r in rows.flatten() {
                            out.push(r);
                        }
                    }
                }
                let _ = resp.send(out);
            }
            DbCmd::Counts { resp } => {
                let total: i64 = db
                    .query_row("SELECT COUNT(*) FROM entries", [], |r| r.get(0))
                    .unwrap_or(0);
                let read: i64 = db
                    .query_row("SELECT COUNT(*) FROM entries WHERE is_read = 1", [], |r| r.get(0))
                    .unwrap_or(0);
                let _ = resp.send((total, read));
            }
            DbCmd::MarkSeq { seq } => {
                let _ = db.execute("UPDATE entries SET is_read = 1 WHERE seq = ?1", params![seq]);
            }
            DbCmd::Prune { keep_days } => {
                prune(&db, keep_days);
            }
            DbCmd::ClearAll => {
                let _ = db.execute("DELETE FROM entries", []);
            }
            DbCmd::ClearAccount { account } => {
                let _ = db.execute("DELETE FROM entries WHERE account = ?1", params![account as i64]);
            }
            DbCmd::Insert { account, service, sender, body, kind, ref_id } => {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0);
                if let Err(e) = db.execute(
                    "INSERT INTO entries(account, service, time, sender, body, kind, ref_id)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![account as i64, service, now, sender, body, kind, ref_id],
                ) {
                    eprintln!("[history] insert: {e}");
                }
            }
            DbCmd::MarkRead { account } => {
                let _ = db.execute(
                    "UPDATE entries SET is_read = 1 WHERE account = ?1 AND is_read = 0",
                    params![account as i64],
                );
            }
        }
    }
    Ok(())
}
