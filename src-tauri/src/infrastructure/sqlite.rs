use std::{
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, Row, params};
use uuid::Uuid;

use crate::{
    application::ports::{Changes, FileStamp, LocalStore, PeerStore, RecordStore, TransferStore},
    domain::{
        clock::Clock,
        entity::Kind,
        error::{Error, Result},
        peer::{Device, Peer},
        record::Record,
        transfer::{Entry, Transfer},
    },
};

/// Une entrée par version du schéma. Ne jamais modifier une entrée publiée.
const MIGRATIONS: &[&str] = &["
    CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
    CREATE TABLE records (
        kind   TEXT NOT NULL,
        id     TEXT NOT NULL,
        fields TEXT NOT NULL,
        seq    INTEGER NOT NULL,
        PRIMARY KEY (kind, id)
    ) STRICT;
    CREATE UNIQUE INDEX records_seq ON records (seq);
    CREATE TABLE peers (
        id        TEXT PRIMARY KEY,
        name      TEXT NOT NULL,
        key       BLOB NOT NULL,
        address   TEXT,
        cursor    INTEGER NOT NULL DEFAULT 0,
        synced_at TEXT
    ) STRICT;
", "
    CREATE TABLE folders (content_id TEXT PRIMARY KEY, path TEXT NOT NULL) STRICT;
    CREATE TABLE stamps (path TEXT PRIMARY KEY, size INTEGER NOT NULL, modified_ms INTEGER NOT NULL) STRICT;
", "
    CREATE TABLE transfers (id TEXT PRIMARY KEY, summary TEXT NOT NULL, manifest TEXT NOT NULL) STRICT;
", "
    ALTER TABLE peers ADD COLUMN shares INTEGER NOT NULL DEFAULT 1;
"];

pub struct SqliteStore {
    connection: Mutex<Connection>,
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Storage(e.to_string())
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Storage(e.to_string())
    }
}

impl SqliteStore {
    pub fn open(path: &Path, device_name: &str) -> Result<Self> {
        let mut db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;

        let version: usize = db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? as usize;
        if version > MIGRATIONS.len() {
            return Err(Error::Storage("base créée par une version plus récente".into()));
        }
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version) {
            let tx = db.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", i as i64 + 1)?;
            tx.commit()?;
        }

        for (key, value) in [("device_id", Uuid::now_v7().to_string()), ("device_name", device_name.into())] {
            db.execute("INSERT OR IGNORE INTO meta VALUES (?1, ?2)", params![key, value])?;
        }
        Ok(Self { connection: Mutex::new(db) })
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        self.connection.lock().unwrap_or_else(|e| e.into_inner())
    }
}

type RawRecord = (String, String, String);

fn raw(row: &Row) -> rusqlite::Result<RawRecord> {
    Ok((row.get(0)?, row.get(1)?, row.get(2)?))
}

fn decode((kind, id, fields): RawRecord) -> Result<Record> {
    let kind = Kind::parse(&kind).ok_or_else(|| Error::Storage(format!("type inconnu : {kind}")))?;
    Ok(Record { kind, id, fields: serde_json::from_str(&fields)? })
}

fn find(db: &Connection, kind: Kind, id: &str) -> Result<Option<Record>> {
    db.prepare_cached("SELECT kind, id, fields FROM records WHERE kind = ?1 AND id = ?2")?
        .query_row(params![kind.as_str(), id], raw)
        .optional()?
        .map(decode)
        .transpose()
}

impl RecordStore for SqliteStore {
    fn list(&self, kind: Kind) -> Result<Vec<Record>> {
        let db = self.db();
        let mut query = db.prepare_cached("SELECT kind, id, fields FROM records WHERE kind = ?1 ORDER BY id")?;
        let rows = query.query_map([kind.as_str()], raw)?.collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter().map(decode).collect()
    }

    fn get(&self, kind: Kind, id: &str) -> Result<Option<Record>> {
        find(&self.db(), kind, id)
    }

    fn latest_clock(&self) -> Result<Option<Clock>> {
        let json: Option<String> = self
            .db()
            .query_row("SELECT value FROM meta WHERE key = 'clock'", [], |r| r.get(0))
            .optional()?;
        json.map(|j| serde_json::from_str(&j).map_err(Error::from)).transpose()
    }

    fn merge(&self, records: Vec<Record>) -> Result<usize> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let mut seq: i64 = tx.query_row("SELECT COALESCE(MAX(seq), 0) FROM records", [], |r| r.get(0))?;
        let stored: Option<String> = tx
            .query_row("SELECT value FROM meta WHERE key = 'clock'", [], |r| r.get(0))
            .optional()?;
        let mut latest: Option<Clock> = stored.map(|j| serde_json::from_str(&j)).transpose()?;
        let mut changed = 0;

        for incoming in records {
            latest = latest.max(incoming.latest_clock().cloned());
            let mut current = find(&tx, incoming.kind, &incoming.id)?
                .unwrap_or_else(|| Record::new(incoming.kind, incoming.id.clone()));
            if !current.merge(incoming) {
                continue;
            }
            seq += 1;
            changed += 1;
            tx.prepare_cached(
                "INSERT INTO records (kind, id, fields, seq) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (kind, id) DO UPDATE SET fields = excluded.fields, seq = excluded.seq",
            )?
            .execute(params![
                current.kind.as_str(),
                current.id,
                serde_json::to_string(&current.fields)?,
                seq
            ])?;
        }
        if let Some(clock) = latest {
            tx.execute("INSERT OR REPLACE INTO meta VALUES ('clock', ?1)", [serde_json::to_string(&clock)?])?;
        }
        tx.commit()?;
        Ok(changed)
    }

    fn changes_since(&self, cursor: i64) -> Result<Changes> {
        let db = self.db();
        let head: i64 = db.query_row("SELECT COALESCE(MAX(seq), 0) FROM records", [], |r| r.get(0))?;
        // Curseur en avance : la base a été restaurée, on renvoie tout.
        let from = if cursor > head { 0 } else { cursor };
        let mut query = db.prepare_cached("SELECT kind, id, fields FROM records WHERE seq > ?1 ORDER BY seq")?;
        let rows = query.query_map([from], raw)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Changes { records: rows.into_iter().map(decode).collect::<Result<_>>()?, head })
    }
}

impl PeerStore for SqliteStore {
    fn device(&self) -> Result<Device> {
        let db = self.db();
        let meta = |key: &str| db.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0));
        Ok(Device { id: meta("device_id")?, name: meta("device_name")? })
    }

    fn rename_device(&self, name: &str) -> Result<()> {
        self.db().execute("UPDATE meta SET value = ?1 WHERE key = 'device_name'", [name])?;
        Ok(())
    }

    fn peers(&self) -> Result<Vec<Peer>> {
        let db = self.db();
        let mut query =
            db.prepare_cached("SELECT id, name, key, address, cursor, synced_at, shares FROM peers ORDER BY name")?;
        let peers = query
            .query_map([], |r| {
                Ok(Peer {
                    device: Device { id: r.get(0)?, name: r.get(1)? },
                    key: r.get(2)?,
                    address: r.get(3)?,
                    cursor: r.get(4)?,
                    synced_at: r.get::<_, Option<String>>(5)?.and_then(|d| d.parse().ok()),
                    shares: r.get(6)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(peers)
    }

    fn save_peer(&self, p: &Peer) -> Result<()> {
        self.db().execute(
            "INSERT OR REPLACE INTO peers (id, name, key, address, cursor, shares) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![p.device.id, p.device.name, p.key, p.address, p.cursor, p.shares],
        )?;
        Ok(())
    }

    fn mark_synced(&self, id: &str, cursor: i64, address: Option<&str>) -> Result<()> {
        self.db().execute(
            "UPDATE peers SET cursor = ?2, address = COALESCE(?3, address), synced_at = ?4 WHERE id = ?1",
            params![id, cursor, address, Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    fn set_peer_shares(&self, id: &str, shares: bool) -> Result<()> {
        self.db().execute("UPDATE peers SET shares = ?2 WHERE id = ?1", params![id, shares])?;
        Ok(())
    }

    fn remove_peer(&self, id: &str) -> Result<()> {
        self.db().execute("DELETE FROM peers WHERE id = ?1", [id])?;
        Ok(())
    }
}

impl LocalStore for SqliteStore {
    fn folders(&self) -> Result<Vec<(String, PathBuf)>> {
        let db = self.db();
        let mut query = db.prepare_cached("SELECT content_id, path FROM folders")?;
        let rows = query.query_map([], |r| Ok((r.get(0)?, PathBuf::from(r.get::<_, String>(1)?))))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn set_folder(&self, content_id: &str, path: &Path) -> Result<()> {
        self.db().execute(
            "INSERT OR REPLACE INTO folders VALUES (?1, ?2)",
            params![content_id, path.to_string_lossy()],
        )?;
        Ok(())
    }

    fn stamp(&self, path: &Path) -> Result<Option<FileStamp>> {
        Ok(self
            .db()
            .prepare_cached("SELECT size, modified_ms FROM stamps WHERE path = ?1")?
            .query_row([path.to_string_lossy()], |r| {
                Ok(FileStamp { size: r.get::<_, i64>(0)? as u64, modified_ms: r.get(1)? })
            })
            .optional()?)
    }

    fn set_stamp(&self, path: &Path, stamp: FileStamp) -> Result<()> {
        self.db().execute(
            "INSERT OR REPLACE INTO stamps VALUES (?1, ?2, ?3)",
            params![path.to_string_lossy(), stamp.size as i64, stamp.modified_ms],
        )?;
        Ok(())
    }
}

impl TransferStore for SqliteStore {
    fn transfers(&self) -> Result<Vec<Transfer>> {
        let db = self.db();
        let mut query = db.prepare_cached("SELECT summary FROM transfers")?;
        let rows = query.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        rows.iter().map(|json| Ok(serde_json::from_str(json)?)).collect()
    }

    fn transfer(&self, id: &str) -> Result<Option<Transfer>> {
        let json: Option<String> = self
            .db()
            .prepare_cached("SELECT summary FROM transfers WHERE id = ?1")?
            .query_row([id], |r| r.get(0))
            .optional()?;
        Ok(json.map(|j| serde_json::from_str(&j)).transpose()?)
    }

    fn manifest(&self, id: &str) -> Result<Vec<Entry>> {
        let json: String =
            self.db().query_row("SELECT manifest FROM transfers WHERE id = ?1", [id], |r| r.get(0))?;
        Ok(serde_json::from_str(&json)?)
    }

    fn save_transfer(&self, transfer: &Transfer, manifest: Option<&[Entry]>) -> Result<()> {
        let summary = serde_json::to_string(transfer)?;
        let db = self.db();
        match manifest {
            Some(entries) => db.execute(
                "INSERT OR REPLACE INTO transfers VALUES (?1, ?2, ?3)",
                params![transfer.id, summary, serde_json::to_string(entries)?],
            )?,
            None => {
                db.execute("UPDATE transfers SET summary = ?2 WHERE id = ?1", params![transfer.id, summary])?
            }
        };
        Ok(())
    }

    fn remove_transfer(&self, id: &str) -> Result<()> {
        self.db().execute("DELETE FROM transfers WHERE id = ?1", [id])?;
        Ok(())
    }
}
