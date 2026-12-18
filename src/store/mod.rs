//! The clip store: one SQLite database, `data\clipjump-rs.db` (PLAN.md §6).
//!
//! A narrow API over `sqlite`. The app's worker thread owns the read-write
//! connection; `--list` opens a second, read-only one (WAL allows readers
//! while the app writes).

pub mod sqlite;
pub mod upkeep;

use std::path::Path;

use crate::model::{self, ClipMeta, Hash, HistoryRow, Kind, Limits, NewClip, NewHistory};
use sqlite::{Access, Db, Error, Result};

/// The schema version this build writes (`PRAGMA user_version`).
pub const SCHEMA_VERSION: i64 = 3;

/// Version 1. `clip.ord` orders a channel: higher is newer. The text of a
/// clip is kept once, in `clip.text`; `clip_format` holds the other formats.
const SCHEMA_V1: &str = "
CREATE TABLE channel(
  id        INTEGER PRIMARY KEY,
  name      TEXT NOT NULL,
  position  INTEGER NOT NULL,
  max_clips INTEGER
);
CREATE TABLE clip(
  id          INTEGER PRIMARY KEY,
  channel_id  INTEGER NOT NULL REFERENCES channel(id),
  ord         INTEGER NOT NULL,
  created_utc INTEGER NOT NULL,
  kind        INTEGER NOT NULL,
  size        INTEGER NOT NULL,
  preview     TEXT NOT NULL,
  text        TEXT,
  fixed       INTEGER NOT NULL DEFAULT 0,
  tags        TEXT NOT NULL DEFAULT '',
  hash        BLOB NOT NULL,
  source_exe  TEXT
);
CREATE INDEX clip_channel_ord ON clip(channel_id, ord);
CREATE TABLE clip_format(
  clip_id INTEGER NOT NULL REFERENCES clip(id) ON DELETE CASCADE,
  name    TEXT NOT NULL,
  data    BLOB NOT NULL,
  PRIMARY KEY(clip_id, name)
);
CREATE TABLE thumb(
  clip_id INTEGER PRIMARY KEY REFERENCES clip(id) ON DELETE CASCADE,
  png     BLOB NOT NULL
);
INSERT INTO channel(id, name, position) VALUES(0, 'Default', 0);
";

/// Version 2 (M7): the history, kept apart from the clips, so deleting a clip
/// doesn't erase it (PLAN.md §6). `size` is the bytes stored in the row.
const SCHEMA_V2: &str = "
CREATE TABLE history(
  id          INTEGER PRIMARY KEY,
  created_utc INTEGER NOT NULL,
  kind        INTEGER NOT NULL,
  size        INTEGER NOT NULL,
  preview     TEXT NOT NULL,
  text        TEXT,
  data        BLOB,
  source_exe  TEXT
);
CREATE INDEX history_created ON history(created_utc);
";

/// Version 3 (M12): a channel's age limit (`max_clips` was there unused since
/// version 1), and when a copy from a sensitive program is deleted. NULL
/// means none. Channel 0's limits are the settings, so its columns stay NULL.
const SCHEMA_V3: &str = "
ALTER TABLE channel ADD COLUMN max_age_days INTEGER;
ALTER TABLE clip ADD COLUMN expires_utc INTEGER;
";

/// What a clip puts back on the clipboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Payload {
    /// CF_UNICODETEXT, without the NUL.
    pub text: Option<String>,
    /// The other formats, by name (`CF_<id>` or a registered name), in the
    /// order they were stored.
    pub formats: Vec<(String, Vec<u8>)>,
}

const META_COLUMNS: &str =
    "id, channel_id, created_utc, kind, size, preview, fixed, tags, hash, source_exe, expires_utc";

pub struct Store {
    db: Db,
    secure_delete: bool,
}

impl Store {
    /// Opens the database for reading and writing, creating and migrating it
    /// as needed.
    pub fn open(path: &Path) -> Result<Store> {
        let db = Db::open(path, Access::ReadWriteCreate)?;
        // journal_mode can't change inside a transaction; it persists in the file.
        db.exec("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;")?;
        // Deleted clips are overwritten with zeros, not left in free pages
        // (M12). Read back: an engine built without it says 0.
        db.exec("PRAGMA secure_delete=ON;")?;
        let secure_delete = db.query_i64("PRAGMA secure_delete")? == 1;
        migrate(&db)?;
        Ok(Store { db, secure_delete })
    }

    /// Whether deleted data is overwritten (`PRAGMA secure_delete`).
    pub fn secure_delete(&self) -> bool {
        self.secure_delete
    }

    /// Copies the write-ahead log into the database and empties it, so the
    /// pages of deleted clips don't stay in the `-wal` file. Returns false
    /// if a reader (the History window, `--list`) kept it from finishing;
    /// the next checkpoint does.
    pub fn checkpoint(&self) -> Result<bool> {
        Ok(self.db.query_i64("PRAGMA wal_checkpoint(TRUNCATE)")? == 0)
    }

    /// Opens an existing database for reading only.
    pub fn open_read_only(path: &Path) -> Result<Store> {
        let db = Db::open(path, Access::ReadOnly)?;
        let v = db.query_i64("PRAGMA user_version")?;
        if v > SCHEMA_VERSION {
            return Err(newer_schema(v));
        }
        if v < 1 {
            return Err(Error::other("the database has no Clipjump Rust tables"));
        }
        Ok(Store { db, secure_delete: false })
    }

    /// Every channel's id and name, by id. Ids run 0, 1, 2, ... without gaps.
    pub fn channels(&self) -> Result<Vec<(u32, String)>> {
        let mut s = self.db.prepare("SELECT id, name FROM channel ORDER BY id")?;
        let mut out = Vec::new();
        while s.step()? {
            out.push((s.col_i64(0) as u32, s.col_text(1).unwrap_or_default()));
        }
        Ok(out)
    }

    /// Adds channel `id` (the next number) unless it exists.
    pub fn add_channel(&self, id: u32, name: &str) -> Result<()> {
        let mut s = self.db.prepare("INSERT OR IGNORE INTO channel(id, name, position) VALUES(?1, ?2, ?1)")?;
        s.bind_i64(1, id as i64)?;
        s.bind_text(2, name)?;
        s.run()
    }

    /// Renames a channel. Returns whether it exists.
    pub fn rename_channel(&self, id: u32, name: &str) -> Result<bool> {
        let mut s = self.db.prepare("UPDATE channel SET name = ?2 WHERE id = ?1")?;
        s.bind_i64(1, id as i64)?;
        s.bind_text(2, name)?;
        s.run()?;
        Ok(self.db.changes() > 0)
    }

    /// Every channel's limits, by id (channel 0's are the settings: none
    /// here).
    pub fn channel_limits(&self) -> Result<Vec<Limits>> {
        let rows = channel_rows(&self.db, "1")?;
        let mut out = vec![Limits::default(); rows.iter().map(|r| r.0 as usize + 1).max().unwrap_or(0)];
        for (id, _, max, age) in rows {
            out[id as usize] = Limits { max_clips: clamp(max), max_age_days: clamp(age) };
        }
        Ok(out)
    }

    /// Sets a channel's limits. Returns whether it exists.
    pub fn set_channel_limits(&self, id: u32, l: Limits) -> Result<bool> {
        let mut s = self.db.prepare("UPDATE channel SET max_clips = ?2, max_age_days = ?3 WHERE id = ?1")?;
        s.bind_i64(1, id as i64)?;
        for (i, v) in [(2, l.max_clips), (3, l.max_age_days)] {
            if v == 0 { s.bind_null(i)? } else { s.bind_i64(i, v as i64)? }
        }
        s.run()?;
        Ok(self.db.changes() > 0)
    }

    #[cfg(test)]
    pub fn channel_name(&self, channel: u32) -> Result<String> {
        let mut s = self.db.prepare("SELECT name FROM channel WHERE id = ?1")?;
        s.bind_i64(1, channel as i64)?;
        if s.step()? {
            Ok(s.col_text(0).unwrap_or_default())
        } else {
            Err(Error::other(format!("no channel {channel}")))
        }
    }

    /// The clips of a channel, newest first.
    pub fn list_channel(&self, channel: u32) -> Result<Vec<ClipMeta>> {
        let mut s =
            self.db.prepare(&format!("SELECT {META_COLUMNS} FROM clip WHERE channel_id = ?1 ORDER BY ord DESC"))?;
        s.bind_i64(1, channel as i64)?;
        let mut out = Vec::new();
        while s.step()? {
            out.push(meta_row(&s));
        }
        Ok(out)
    }

    /// One clip's metadata; None if there is no such clip.
    pub fn clip_meta(&self, id: i64) -> Result<Option<ClipMeta>> {
        let mut s = self.db.prepare(&format!("SELECT {META_COLUMNS} FROM clip WHERE id = ?1"))?;
        s.bind_i64(1, id)?;
        Ok(if s.step()? { Some(meta_row(&s)) } else { None })
    }

    /// Gives clip `id` the contents of `clip` (an edited clip): its kind,
    /// text, formats, picture, size, preview and hash. Its place, channel,
    /// fixed mark, tags, time and source stay. Returns the clip's new
    /// metadata, or None if there is no such clip.
    pub fn edit_clip(&self, id: i64, clip: &NewClip) -> Result<Option<ClipMeta>> {
        let found = self.db.transaction(|db| {
            let mut s =
                db.prepare("UPDATE clip SET kind = ?2, size = ?3, preview = ?4, text = ?5, hash = ?6 WHERE id = ?1")?;
            s.bind_i64(1, id)?;
            s.bind_i64(2, clip.kind as i64)?;
            s.bind_i64(3, clip.size.min(i64::MAX as u64) as i64)?;
            s.bind_text(4, &clip.preview)?;
            s.bind_opt_text(5, clip.text.as_deref())?;
            s.bind_blob(6, &clip.hash)?;
            s.run()?;
            drop(s);
            if db.changes() == 0 {
                return Ok(false);
            }
            for sql in ["DELETE FROM clip_format WHERE clip_id = ?1", "DELETE FROM thumb WHERE clip_id = ?1"] {
                let mut s = db.prepare(sql)?;
                s.bind_i64(1, id)?;
                s.run()?;
            }
            let mut s = db.prepare("INSERT INTO clip_format(clip_id, name, data) VALUES(?1, ?2, ?3)")?;
            for (name, data) in &clip.formats {
                s.reset();
                s.bind_i64(1, id)?;
                s.bind_text(2, name)?;
                s.bind_blob(3, data)?;
                s.run()?;
            }
            drop(s);
            if let Some(png) = &clip.thumb {
                let mut s = db.prepare("INSERT INTO thumb(clip_id, png) VALUES(?1, ?2)")?;
                s.bind_i64(1, id)?;
                s.bind_blob(2, png)?;
                s.run()?;
            }
            Ok(true)
        })?;
        if found { self.clip_meta(id) } else { Ok(None) }
    }

    /// Puts the clips of `channel` in the order `ids` (newest first), which
    /// must hold exactly the channel's clips (the Organizer). Returns false,
    /// changing nothing, if it doesn't.
    pub fn set_order(&self, channel: u32, ids: &[i64]) -> Result<bool> {
        self.db.transaction(|db| {
            let mut now: Vec<i64> = channel_order(db, channel)?.into_iter().map(|(id, _)| id).collect();
            let mut want = ids.to_vec();
            now.sort_unstable();
            want.sort_unstable();
            if now != want {
                return Ok(false);
            }
            write_order(db, ids)?;
            Ok(true)
        })
    }

    /// Swaps two channels: their names, limits and clips (Move up and Move
    /// down in the Organizer). Channel ids stay, as they have no gaps.
    pub fn swap_channels(&self, a: u32, b: u32) -> Result<()> {
        if a == b {
            return Ok(());
        }
        self.db.transaction(|db| {
            // Read both first: an UPDATE with a subquery would see the row it
            // changed already.
            let rows = channel_rows(db, &format!("id IN ({a}, {b})"))?;
            let [row_a, row_b] = rows.as_slice() else {
                return Err(Error::other(format!("no channels {a} and {b}")));
            };
            set_channel_row(db, a as i64, row_b)?;
            set_channel_row(db, b as i64, row_a)?;
            let mut s = db.prepare(
                "UPDATE clip SET channel_id = (CASE channel_id WHEN ?1 THEN ?2 ELSE ?1 END) \
                 WHERE channel_id IN (?1, ?2)",
            )?;
            s.bind_i64(1, a as i64)?;
            s.bind_i64(2, b as i64)?;
            s.run()
        })
    }

    /// Deletes channel `id` (not channel 0) and its clips; the channels after
    /// it move down one, so ids keep having no gaps. Returns the ids of the
    /// clips deleted.
    pub fn delete_channel(&self, id: u32) -> Result<Vec<i64>> {
        if id == 0 {
            return Err(Error::other("channel 0 can't be deleted"));
        }
        self.db.transaction(|db| {
            let gone: Vec<i64> = channel_order(db, id)?.into_iter().map(|(x, _)| x).collect();
            delete_ids(db, &gone)?;
            let names = channel_rows(db, &format!("id > {id}"))?;
            for row in &names {
                set_channel_row(db, row.0 - 1, row)?;
            }
            let mut s = db.prepare("UPDATE clip SET channel_id = channel_id - 1 WHERE channel_id > ?1")?;
            s.bind_i64(1, id as i64)?;
            s.run()?;
            drop(s);
            let last = names.last().map_or(id as i64, |row| row.0);
            let mut s = db.prepare("DELETE FROM channel WHERE id = ?1")?;
            s.bind_i64(1, last)?;
            s.run()?;
            Ok(gone)
        })
    }

    /// The id and hash of the newest clip in a channel that isn't fixed: the
    /// one a new copy is compared with to skip duplicates.
    pub fn newest(&self, channel: u32) -> Result<Option<(i64, Hash)>> {
        let mut s = self
            .db
            .prepare("SELECT id, hash FROM clip WHERE channel_id = ?1 AND fixed = 0 ORDER BY ord DESC LIMIT 1")?;
        s.bind_i64(1, channel as i64)?;
        if !s.step()? {
            return Ok(None);
        }
        let blob = s.col_blob(1);
        Ok(Some((s.col_i64(0), Hash::try_from(blob.as_slice()).unwrap_or_default())))
    }

    /// The data of a clip, for putting it back on the clipboard. None if the
    /// clip doesn't exist (any more).
    pub fn payload(&self, id: i64) -> Result<Option<Payload>> {
        let mut s = self.db.prepare("SELECT text FROM clip WHERE id = ?1")?;
        s.bind_i64(1, id)?;
        if !s.step()? {
            return Ok(None);
        }
        let text = s.col_text(0);
        drop(s);
        let mut s = self.db.prepare("SELECT name, data FROM clip_format WHERE clip_id = ?1 ORDER BY rowid")?;
        s.bind_i64(1, id)?;
        let mut formats = Vec::new();
        while s.step()? {
            formats.push((s.col_text(0).unwrap_or_default(), s.col_blob(1)));
        }
        Ok(Some(Payload { text, formats }))
    }

    /// What a clip holds, for its properties (the Organizer's Alt+Enter): the
    /// text as `CF_13` (UTF-16 bytes with the NUL), then each stored format's
    /// name and size, in the order they were stored. None if it is gone.
    pub fn format_sizes(&self, id: i64) -> Result<Option<Vec<(String, u64)>>> {
        let mut s = self.db.prepare("SELECT text FROM clip WHERE id = ?1")?;
        s.bind_i64(1, id)?;
        if !s.step()? {
            return Ok(None);
        }
        let mut out = Vec::new();
        if let Some(t) = s.col_text(0) {
            out.push((
                crate::capture::format_name(crate::capture::CF_UNICODETEXT),
                (t.encode_utf16().count() as u64 + 1) * 2,
            ));
        }
        drop(s);
        let mut s = self.db.prepare("SELECT name, length(data) FROM clip_format WHERE clip_id = ?1 ORDER BY rowid")?;
        s.bind_i64(1, id)?;
        while s.step()? {
            out.push((s.col_text(0).unwrap_or_default(), s.col_i64(1).max(0) as u64));
        }
        Ok(Some(out))
    }

    /// The picture an image clip's preview shows: its thumbnail, or for an
    /// image small enough to have none, the stored PNG itself.
    pub fn thumb(&self, id: i64) -> Result<Option<Vec<u8>>> {
        let mut s = self.db.prepare(
            "SELECT png FROM thumb WHERE clip_id = ?1 \
             UNION ALL SELECT data FROM clip_format WHERE clip_id = ?1 AND name = ?2 LIMIT 1",
        )?;
        s.bind_i64(1, id)?;
        s.bind_text(2, crate::capture::FMT_PNG)?;
        Ok(if s.step()? { Some(s.col_blob(0)) } else { None })
    }

    /// Gives clip `id` the formats, size and source of `clip`: the same text
    /// copied again with other formatting. Returns whether anything changed.
    pub fn update_formats(&self, id: i64, clip: &NewClip) -> Result<bool> {
        match self.payload(id)? {
            Some(p) if p.formats != clip.formats => {}
            _ => return Ok(false),
        }
        self.db.transaction(|db| {
            let mut s = db.prepare("DELETE FROM clip_format WHERE clip_id = ?1")?;
            s.bind_i64(1, id)?;
            s.run()?;
            drop(s);
            let mut s = db.prepare("INSERT INTO clip_format(clip_id, name, data) VALUES(?1, ?2, ?3)")?;
            for (name, data) in &clip.formats {
                s.reset();
                s.bind_i64(1, id)?;
                s.bind_text(2, name)?;
                s.bind_blob(3, data)?;
                s.run()?;
            }
            drop(s);
            let mut s = db.prepare("UPDATE clip SET size = ?2, source_exe = ?3 WHERE id = ?1")?;
            s.bind_i64(1, id)?;
            s.bind_i64(2, clip.size.min(i64::MAX as u64) as i64)?;
            s.bind_opt_text(3, clip.source_exe.as_deref())?;
            s.run()
        })?;
        Ok(true)
    }

    /// Deletes a clip and its formats. Returns whether it existed.
    pub fn delete_clip(&self, id: i64) -> Result<bool> {
        self.db.transaction(|db| {
            // Explicit, rather than relying on ON DELETE CASCADE alone.
            let mut s = db.prepare("DELETE FROM clip_format WHERE clip_id = ?1")?;
            s.bind_i64(1, id)?;
            s.run()?;
            drop(s);
            let mut s = db.prepare("DELETE FROM thumb WHERE clip_id = ?1")?;
            s.bind_i64(1, id)?;
            s.run()?;
            drop(s);
            let mut s = db.prepare("DELETE FROM clip WHERE id = ?1")?;
            s.bind_i64(1, id)?;
            s.run()?;
            Ok(db.changes() > 0)
        })
    }

    /// Deletes the clips of `channel` beyond the newest `keep` (fixed clips
    /// stay, but count). Returns the ids deleted, in one transaction.
    pub fn trim_channel(&self, channel: u32, keep: u32) -> Result<Vec<i64>> {
        self.db.transaction(|db| {
            let mut s = db.prepare(
                "SELECT id FROM (SELECT id, fixed FROM clip WHERE channel_id = ?1 ORDER BY ord DESC LIMIT -1 OFFSET ?2) \
                 WHERE fixed = 0",
            )?;
            s.bind_i64(1, channel as i64)?;
            s.bind_i64(2, keep as i64)?;
            let mut ids = Vec::new();
            while s.step()? {
                ids.push(s.col_i64(0));
            }
            drop(s);
            delete_ids(db, &ids)?;
            Ok(ids)
        })
    }

    /// Deletes every clip of `channel`, fixed ones too (Delete all). Returns
    /// the ids deleted.
    pub fn clear_channel(&self, channel: u32) -> Result<Vec<i64>> {
        self.db.transaction(|db| {
            let ids: Vec<i64> = channel_order(db, channel)?.into_iter().map(|(id, _)| id).collect();
            delete_ids(db, &ids)?;
            Ok(ids)
        })
    }

    /// Deletes the clips of `channel` copied before `cutoff` (ms, UTC) that
    /// aren't fixed (`max_age_days`). Returns the ids deleted.
    pub fn trim_age(&self, channel: u32, cutoff: i64) -> Result<Vec<i64>> {
        self.delete_where("channel_id = ?1 AND created_utc < ?2 AND fixed = 0", &[channel as i64, cutoff])
    }

    /// Deletes the clips of `channel` that aren't fixed (`keep_session`).
    pub fn clear_unfixed(&self, channel: u32) -> Result<Vec<i64>> {
        self.delete_where("channel_id = ?1 AND fixed = 0", &[channel as i64])
    }

    /// Deletes every clip of every channel, fixed ones too; the channels stay
    /// (Delete all clips in the tray menu).
    pub fn clear_all(&self) -> Result<Vec<i64>> {
        self.delete_where("1", &[])
    }

    /// Deletes the copies from sensitive programs whose time is up at `now`,
    /// unless they were fixed since. Returns the ids deleted.
    pub fn delete_expired(&self, now: i64) -> Result<Vec<i64>> {
        self.delete_where("expires_utc IS NOT NULL AND expires_utc <= ?1 AND fixed = 0", &[now])
    }

    /// Deletes the clips matching `filter` (with `params` as ?1, ?2, ...) in
    /// one transaction; returns their ids.
    fn delete_where(&self, filter: &str, params: &[i64]) -> Result<Vec<i64>> {
        self.db.transaction(|db| {
            let mut s = db.prepare(&format!("SELECT id FROM clip WHERE {filter}"))?;
            for (i, &p) in params.iter().enumerate() {
                s.bind_i64(i as i32 + 1, p)?;
            }
            let mut ids = Vec::new();
            while s.step()? {
                ids.push(s.col_i64(0));
            }
            drop(s);
            delete_ids(db, &ids)?;
            Ok(ids)
        })
    }

    /// Copies clip `id`, with its formats, picture, tags and fixed mark, to
    /// the front of channel `to` (fixed clips keep their places). Returns the
    /// new clip's id, or None if there is no such clip.
    pub fn copy_clip(&self, id: i64, to: u32) -> Result<Option<i64>> {
        self.db.transaction(|db| {
            let mut s = db.prepare(
                "INSERT INTO clip(channel_id, ord, created_utc, kind, size, preview, text, fixed, tags, hash, source_exe, \
                 expires_utc) \
                 SELECT ?2, (SELECT COALESCE(MAX(ord), 0) + 1 FROM clip WHERE channel_id = ?2), \
                 created_utc, kind, size, preview, text, fixed, tags, hash, source_exe, expires_utc FROM clip WHERE id = ?1",
            )?;
            s.bind_i64(1, id)?;
            s.bind_i64(2, to as i64)?;
            s.run()?;
            drop(s);
            if db.changes() == 0 {
                return Ok(None);
            }
            let new = db.last_insert_rowid();
            for sql in [
                "INSERT INTO clip_format(clip_id, name, data) SELECT ?2, name, data FROM clip_format WHERE clip_id = ?1 \
                 ORDER BY rowid",
                "INSERT INTO thumb(clip_id, png) SELECT ?2, png FROM thumb WHERE clip_id = ?1",
            ] {
                let mut s = db.prepare(sql)?;
                s.bind_i64(1, id)?;
                s.bind_i64(2, new)?;
                s.run()?;
            }
            place_newest(db, to)?;
            Ok(Some(new))
        })
    }

    /// Moves clip `id` to the front of channel `to`; to its own channel, this
    /// is `move_to_front`. Fixed clips keep their places. Returns whether the
    /// clip exists.
    pub fn move_clip(&self, id: i64, to: u32) -> Result<bool> {
        let mut s = self.db.prepare("SELECT channel_id FROM clip WHERE id = ?1")?;
        s.bind_i64(1, id)?;
        if !s.step()? {
            return Ok(false);
        }
        let from = s.col_i64(0) as u32;
        drop(s);
        if from == to {
            return Ok(self.move_to_front(to, id)?.is_some());
        }
        self.db.transaction(|db| {
            let mut s = db.prepare(
                "UPDATE clip SET channel_id = ?2, \
                 ord = (SELECT COALESCE(MAX(ord), 0) + 1 FROM clip WHERE channel_id = ?2) WHERE id = ?1",
            )?;
            s.bind_i64(1, id)?;
            s.bind_i64(2, to as i64)?;
            s.run()?;
            drop(s);
            place_newest(db, to)?;
            Ok(true)
        })
    }

    /// Fixes or unfixes a clip. Returns whether it exists.
    pub fn set_fixed(&self, id: i64, fixed: bool) -> Result<bool> {
        let mut s = self.db.prepare("UPDATE clip SET fixed = ?2 WHERE id = ?1")?;
        s.bind_i64(1, id)?;
        s.bind_i64(2, fixed as i64)?;
        s.run()?;
        Ok(self.db.changes() > 0)
    }

    /// Sets a clip's tags (space-separated). Returns whether it exists.
    pub fn set_tags(&self, id: i64, tags: &str) -> Result<bool> {
        let mut s = self.db.prepare("UPDATE clip SET tags = ?2 WHERE id = ?1")?;
        s.bind_i64(1, id)?;
        s.bind_text(2, tags)?;
        s.run()?;
        Ok(self.db.changes() > 0)
    }

    /// Moves clip `id` to the front of its channel (Q in paste mode); fixed
    /// clips keep their positions (`model::move_to_front`). Returns the
    /// channel's new order, newest first, or None if there is no such clip.
    pub fn move_to_front(&self, channel: u32, id: i64) -> Result<Option<Vec<i64>>> {
        self.db.transaction(|db| {
            let order = channel_order(db, channel)?;
            let Some(index) = order.iter().position(|&(x, _)| x == id) else { return Ok(None) };
            let order: Vec<i64> = model::move_to_front(order, index, |&(_, f)| f).into_iter().map(|(x, _)| x).collect();
            write_order(db, &order)?;
            Ok(Some(order))
        })
    }

    /// Adds a clip as the newest in `channel`, in one transaction. Fixed clips
    /// keep their positions (`model::insert_newest`); when there are any, the
    /// channel's new order (newest first) comes back too. `expires`: when a
    /// copy from a sensitive program is deleted (ms, UTC).
    pub fn add_clip(&self, channel: u32, clip: &NewClip, expires: Option<i64>) -> Result<(ClipMeta, Option<Vec<i64>>)> {
        let (id, order) = self.db.transaction(|db| {
            let mut s = db.prepare("SELECT COALESCE(MAX(ord), 0) + 1 FROM clip WHERE channel_id = ?1")?;
            s.bind_i64(1, channel as i64)?;
            s.step()?;
            let ord = s.col_i64(0);
            drop(s);

            let mut s = db.prepare(
                "INSERT INTO clip(channel_id, ord, created_utc, kind, size, preview, text, hash, source_exe, expires_utc) \
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            )?;
            s.bind_i64(1, channel as i64)?;
            s.bind_i64(2, ord)?;
            s.bind_i64(3, clip.created_utc)?;
            s.bind_i64(4, clip.kind as i64)?;
            s.bind_i64(5, clip.size.min(i64::MAX as u64) as i64)?;
            s.bind_text(6, &clip.preview)?;
            s.bind_opt_text(7, clip.text.as_deref())?;
            s.bind_blob(8, &clip.hash)?;
            s.bind_opt_text(9, clip.source_exe.as_deref())?;
            match expires {
                Some(t) => s.bind_i64(10, t)?,
                None => s.bind_null(10)?,
            }
            s.run()?;
            drop(s);
            let id = db.last_insert_rowid();

            if !clip.formats.is_empty() {
                let mut s = db.prepare("INSERT INTO clip_format(clip_id, name, data) VALUES(?1, ?2, ?3)")?;
                for (name, data) in &clip.formats {
                    s.reset();
                    s.bind_i64(1, id)?;
                    s.bind_text(2, name)?;
                    s.bind_blob(3, data)?;
                    s.run()?;
                }
            }
            if let Some(png) = &clip.thumb {
                let mut s = db.prepare("INSERT INTO thumb(clip_id, png) VALUES(?1, ?2)")?;
                s.bind_i64(1, id)?;
                s.bind_blob(2, png)?;
                s.run()?;
            }
            Ok((id, place_newest(db, channel)?))
        })?;
        let meta = ClipMeta {
            id,
            channel,
            created_utc: clip.created_utc,
            kind: clip.kind,
            size: clip.size,
            preview: clip.preview.clone(),
            fixed: false,
            tags: String::new(),
            hash: clip.hash,
            source_exe: clip.source_exe.clone(),
            expires_utc: expires,
        };
        Ok((meta, order))
    }

    /// Every clip's text to search (search-paste mode, PLAN.md §1.3): the
    /// text, or the preview of a clip without one (file names, image size),
    /// with the tags after it.
    pub fn search_texts(&self) -> Result<Vec<(i64, String)>> {
        let mut s = self.db.prepare("SELECT id, COALESCE(text, preview), tags FROM clip")?;
        let mut out = Vec::new();
        while s.step()? {
            let mut t = s.col_text(1).unwrap_or_default();
            let tags = s.col_text(2).unwrap_or_default();
            if !tags.is_empty() {
                t.push('\n');
                t.push_str(&tags);
            }
            out.push((s.col_i64(0), t));
        }
        Ok(out)
    }

    // History (PLAN.md §1.6).

    /// Adds a history entry; returns its id.
    pub fn add_history(&self, h: &NewHistory) -> Result<i64> {
        let mut s = self.db.prepare(
            "INSERT INTO history(created_utc, kind, size, preview, text, data, source_exe) \
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )?;
        s.bind_i64(1, h.created_utc)?;
        s.bind_i64(2, h.kind as i64)?;
        s.bind_i64(3, h.size().min(i64::MAX as u64) as i64)?;
        s.bind_text(4, &h.preview)?;
        s.bind_opt_text(5, h.text.as_deref())?;
        match &h.data {
            Some(d) => s.bind_blob(6, d)?,
            None => s.bind_null(6)?,
        }
        s.bind_opt_text(7, h.source_exe.as_deref())?;
        s.run()?;
        Ok(self.db.last_insert_rowid())
    }

    /// The history entries with an id above `after`, oldest first.
    pub fn list_history(&self, after: i64) -> Result<Vec<HistoryRow>> {
        let mut s = self.db.prepare(
            "SELECT id, created_utc, kind, size, preview, text, source_exe FROM history WHERE id > ?1 ORDER BY id",
        )?;
        s.bind_i64(1, after)?;
        let mut out = Vec::new();
        while s.step()? {
            out.push(HistoryRow {
                id: s.col_i64(0),
                created_utc: s.col_i64(1),
                kind: Kind::from_i64(s.col_i64(2)),
                size: s.col_i64(3).max(0) as u64,
                preview: s.col_text(4).unwrap_or_default(),
                text: s.col_text(5),
                source_exe: s.col_text(6),
            });
        }
        Ok(out)
    }

    /// A history entry's kind and what it puts on the clipboard; None if it
    /// is gone.
    pub fn history_payload(&self, id: i64) -> Result<Option<(Kind, Payload)>> {
        let mut s = self.db.prepare("SELECT kind, text, data FROM history WHERE id = ?1")?;
        s.bind_i64(1, id)?;
        if !s.step()? {
            return Ok(None);
        }
        let kind = Kind::from_i64(s.col_i64(0));
        let data = (!s.col_is_null(2)).then(|| s.col_blob(2));
        Ok(Some((kind, crate::capture::history_payload(kind, s.col_text(1), data))))
    }

    /// The creation times of all history entries, to tell how many a shorter
    /// `keep_days` would delete.
    pub fn history_times(&self) -> Result<Vec<i64>> {
        let mut s = self.db.prepare("SELECT created_utc FROM history")?;
        let mut out = Vec::new();
        while s.step()? {
            out.push(s.col_i64(0));
        }
        Ok(out)
    }

    /// The number of history entries and the bytes they hold.
    pub fn history_stats(&self) -> Result<(u64, u64)> {
        let mut s = self.db.prepare("SELECT count(*), COALESCE(sum(size), 0) FROM history")?;
        s.step()?;
        Ok((s.col_i64(0).max(0) as u64, s.col_i64(1).max(0) as u64))
    }

    /// Replaces the text of history entry `id` (a text entry; Ctrl+H in the
    /// History window). Returns whether there is such an entry.
    pub fn edit_history(&self, id: i64, text: &str) -> Result<bool> {
        let mut s =
            self.db.prepare("UPDATE history SET text = ?2, preview = ?3, size = ?4 WHERE id = ?1 AND kind = ?5")?;
        s.bind_i64(1, id)?;
        s.bind_text(2, text)?;
        s.bind_text(3, &text.chars().take(crate::capture::PREVIEW_CHARS).collect::<String>())?;
        s.bind_i64(4, text.len() as i64)?;
        s.bind_i64(5, Kind::Text as i64)?;
        s.run()?;
        Ok(self.db.changes() > 0)
    }

    /// Deletes history entries; returns how many there were.
    pub fn delete_history(&self, ids: &[i64]) -> Result<usize> {
        self.db.transaction(|db| {
            let mut s = db.prepare("DELETE FROM history WHERE id = ?1")?;
            let mut n = 0;
            for &id in ids {
                s.reset();
                s.bind_i64(1, id)?;
                s.run()?;
                n += db.changes() as usize;
            }
            Ok(n)
        })
    }

    /// Deletes the history entries made before `cutoff` (ms, UTC); returns how
    /// many.
    pub fn trim_history(&self, cutoff: i64) -> Result<usize> {
        let mut s = self.db.prepare("DELETE FROM history WHERE created_utc < ?1")?;
        s.bind_i64(1, cutoff)?;
        s.run()?;
        Ok(self.db.changes() as usize)
    }
}

/// The newest clip of `channel` by `ord` was just added: puts fixed clips
/// back in their places (`model::insert_newest`). Returns the channel's new
/// order, newest first, if anything moved.
fn place_newest(db: &Db, channel: u32) -> Result<Option<Vec<i64>>> {
    let order = channel_order(db, channel)?;
    if !order[1..].iter().any(|&(_, fixed)| fixed) {
        return Ok(None);
    }
    let order: Vec<i64> =
        model::insert_newest(order[1..].to_vec(), order[0], |&(_, f)| f).into_iter().map(|(x, _)| x).collect();
    write_order(db, &order)?;
    Ok(Some(order))
}

/// A `META_COLUMNS` row.
fn meta_row(s: &sqlite::Stmt) -> ClipMeta {
    let mut hash = Hash::default();
    let blob = s.col_blob(8);
    if blob.len() == hash.len() {
        hash.copy_from_slice(&blob);
    }
    ClipMeta {
        id: s.col_i64(0),
        channel: s.col_i64(1) as u32,
        created_utc: s.col_i64(2),
        kind: Kind::from_i64(s.col_i64(3)),
        size: s.col_i64(4).max(0) as u64,
        preview: s.col_text(5).unwrap_or_default(),
        fixed: s.col_i64(6) != 0,
        tags: s.col_text(7).unwrap_or_default(),
        hash,
        source_exe: s.col_text(9),
        expires_utc: (!s.col_is_null(10)).then(|| s.col_i64(10)),
    }
}

/// Deletes clips with their formats and pictures (inside a transaction).
/// A channel row: id, name, max_clips, max_age_days.
type ChannelRow = (i64, String, Option<i64>, Option<i64>);

/// Channel rows matching `filter`, by id.
fn channel_rows(db: &Db, filter: &str) -> Result<Vec<ChannelRow>> {
    let mut s =
        db.prepare(&format!("SELECT id, name, max_clips, max_age_days FROM channel WHERE {filter} ORDER BY id"))?;
    let mut v = Vec::new();
    let opt = |s: &sqlite::Stmt, i| (!s.col_is_null(i)).then(|| s.col_i64(i));
    while s.step()? {
        v.push((s.col_i64(0), s.col_text(1).unwrap_or_default(), opt(&s, 2), opt(&s, 3)));
    }
    Ok(v)
}

/// Writes a channel row's name and limits to channel `id`.
fn set_channel_row(db: &Db, id: i64, (_, name, max_clips, max_age): &ChannelRow) -> Result<()> {
    let mut s = db.prepare("UPDATE channel SET name = ?2, max_clips = ?3, max_age_days = ?4 WHERE id = ?1")?;
    s.bind_i64(1, id)?;
    s.bind_text(2, name)?;
    for (i, v) in [(3, max_clips), (4, max_age)] {
        match v {
            Some(m) => s.bind_i64(i, *m)?,
            None => s.bind_null(i)?,
        }
    }
    s.run()
}

/// A stored limit as a number (NULL, 0 or nonsense = none).
fn clamp(v: Option<i64>) -> u32 {
    v.unwrap_or(0).clamp(0, u32::MAX as i64) as u32
}

fn delete_ids(db: &Db, ids: &[i64]) -> Result<()> {
    for sql in [
        "DELETE FROM clip_format WHERE clip_id = ?1",
        "DELETE FROM thumb WHERE clip_id = ?1",
        "DELETE FROM clip WHERE id = ?1",
    ] {
        let mut s = db.prepare(sql)?;
        for &id in ids {
            s.reset();
            s.bind_i64(1, id)?;
            s.run()?;
        }
    }
    Ok(())
}

/// The clips of a channel, newest first, with their fixed flag.
fn channel_order(db: &Db, channel: u32) -> Result<Vec<(i64, bool)>> {
    let mut s = db.prepare("SELECT id, fixed FROM clip WHERE channel_id = ?1 ORDER BY ord DESC")?;
    s.bind_i64(1, channel as i64)?;
    let mut out = Vec::new();
    while s.step()? {
        out.push((s.col_i64(0), s.col_i64(1) != 0));
    }
    Ok(out)
}

/// Gives the clips `ids` (newest first) `ord` values in that order.
fn write_order(db: &Db, ids: &[i64]) -> Result<()> {
    let mut s = db.prepare("UPDATE clip SET ord = ?2 WHERE id = ?1")?;
    for (i, &id) in ids.iter().enumerate() {
        s.reset();
        s.bind_i64(1, id)?;
        s.bind_i64(2, (ids.len() - i) as i64)?;
        s.run()?;
    }
    Ok(())
}

fn newer_schema(v: i64) -> Error {
    Error::other(format!(
        "the database was made by a newer Clipjump Rust (schema version {v}; this version knows up to {SCHEMA_VERSION})"
    ))
}

/// Brings the schema up to `SCHEMA_VERSION`, one step per version.
fn migrate(db: &Db) -> Result<()> {
    let v = db.query_i64("PRAGMA user_version")?;
    if v > SCHEMA_VERSION {
        return Err(newer_schema(v));
    }
    if v < 1 {
        db.transaction(|db| {
            db.exec(SCHEMA_V1)?;
            db.exec("PRAGMA user_version = 1")
        })?;
    }
    if v < 2 {
        db.transaction(|db| {
            db.exec(SCHEMA_V2)?;
            db.exec("PRAGMA user_version = 2")
        })?;
    }
    if v < 3 {
        db.transaction(|db| {
            db.exec(SCHEMA_V3)?;
            db.exec("PRAGMA user_version = 3")
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(name: &str) -> TempDir {
            let d = std::env::temp_dir().join(format!("clipjump-rs-store-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            TempDir(d)
        }
        fn db(&self) -> PathBuf {
            self.0.join("clipjump-rs.db")
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn clip(text: &str, t: i64) -> NewClip {
        let mut hash = Hash::default();
        hash[..text.len().min(16)].copy_from_slice(&text.as_bytes()[..text.len().min(16)]);
        NewClip {
            created_utc: t,
            kind: Kind::Text,
            size: (text.len() * 2 + 2) as u64,
            preview: text.to_string(),
            text: Some(text.to_string()),
            formats: vec![("CF_16".to_string(), vec![9, 4, 0, 0])],
            thumb: None,
            hash,
            source_exe: Some("notepad.exe".into()),
            sensitive: false,
        }
    }

    impl Store {
        /// `add_clip` without the order.
        fn add(&self, channel: u32, c: &NewClip) -> Result<ClipMeta> {
            self.add_clip(channel, c, None).map(|(m, _)| m)
        }

        fn ids(&self) -> Vec<i64> {
            self.list_channel(0).unwrap().iter().map(|c| c.id).collect()
        }
    }

    #[test]
    fn fixed_clips_keep_their_place_and_tags_are_kept() {
        let t = TempDir::new("fixed");
        let s = Store::open(&t.db()).unwrap();
        let a = s.add(0, &clip("a", 1)).unwrap().id;
        let b = s.add(0, &clip("b", 2)).unwrap().id;
        let c = s.add(0, &clip("c", 3)).unwrap().id;
        assert_eq!(s.ids(), [c, b, a]);
        // Fix b (second newest): a new clip goes first, b stays second.
        assert!(s.set_fixed(b, true).unwrap());
        assert!(!s.set_fixed(999, true).unwrap());
        let (d, order) = s.add_clip(0, &clip("d", 4), None).unwrap();
        assert_eq!(order, Some(vec![d.id, b, c, a]));
        assert_eq!(s.ids(), [d.id, b, c, a]);
        assert!(s.list_channel(0).unwrap()[1].fixed);
        // The duplicate check skips the fixed clip.
        assert_eq!(s.newest(0).unwrap().map(|(id, _)| id), Some(d.id));
        // Q on the oldest: it goes first, b stays second.
        assert_eq!(s.move_to_front(0, a).unwrap(), Some(vec![a, b, d.id, c]));
        assert_eq!(s.ids(), [a, b, d.id, c]);
        assert_eq!(s.move_to_front(0, 999).unwrap(), None);
        // Unfixed: the next clip simply goes first.
        s.set_fixed(b, false).unwrap();
        let (e, order) = s.add_clip(0, &clip("e", 5), None).unwrap();
        assert_eq!(order, None);
        assert_eq!(s.ids(), [e.id, a, b, d.id, c]);
        // Tags.
        assert!(s.set_tags(c, "work urgent").unwrap());
        let list = s.list_channel(0).unwrap();
        assert_eq!(list.iter().find(|m| m.id == c).unwrap().tags, "work urgent");
        assert!(!s.set_tags(999, "x").unwrap());
    }

    #[test]
    fn channels_add_and_rename() {
        let t = TempDir::new("channels");
        let s = Store::open(&t.db()).unwrap();
        assert_eq!(s.channels().unwrap(), [(0, "Default".to_string())]);
        s.add_channel(1, "1").unwrap();
        s.add_channel(2, "work").unwrap();
        // Adding an existing one changes nothing.
        s.add_channel(1, "other").unwrap();
        assert!(s.rename_channel(1, "_secret").unwrap());
        assert!(!s.rename_channel(9, "x").unwrap());
        assert_eq!(
            s.channels().unwrap(),
            [(0, "Default".to_string()), (1, "_secret".to_string()), (2, "work".to_string())]
        );
        assert_eq!(s.channel_name(2).unwrap(), "work");
        // Channels keep their clips apart.
        let a = s.add(0, &clip("a", 1)).unwrap();
        let b = s.add(2, &clip("b", 2)).unwrap();
        assert_eq!(s.list_channel(0).unwrap(), [a]);
        assert_eq!(s.list_channel(2).unwrap(), std::slice::from_ref(&b));
        assert_eq!(s.newest(1).unwrap(), None);
        assert_eq!(s.newest(2).unwrap(), Some((b.id, b.hash)));
    }

    #[test]
    fn copy_move_and_clear() {
        let t = TempDir::new("copymove");
        let s = Store::open(&t.db()).unwrap();
        s.add_channel(1, "1").unwrap();
        let image = NewClip {
            kind: Kind::Image,
            formats: vec![("PNG".to_string(), b"png".to_vec())],
            thumb: Some(b"thumb".to_vec()),
            ..clip("img", 1)
        };
        let a = s.add(0, &image).unwrap().id;
        let b = s.add(0, &clip("b", 2)).unwrap().id;
        s.set_tags(a, "x y").unwrap();
        let x = s.add(1, &clip("x", 3)).unwrap().id;
        let y = s.add(1, &clip("y", 4)).unwrap().id;
        // Fix x (the older of two): a copy goes first, x stays second.
        s.set_fixed(x, true).unwrap();
        let c = s.copy_clip(a, 1).unwrap().unwrap();
        assert_eq!(s.copy_clip(999, 1).unwrap(), None);
        let ids = |ch| s.list_channel(ch).unwrap().iter().map(|m| m.id).collect::<Vec<_>>();
        assert_eq!(ids(1), [c, x, y]);
        assert_eq!(ids(0), [b, a], "the copy leaves the original");
        let copy = s.list_channel(1).unwrap().remove(0);
        assert_eq!((copy.channel, copy.kind, copy.tags.as_str(), copy.created_utc), (1, Kind::Image, "x y", 1));
        assert_eq!(s.payload(c).unwrap(), s.payload(a).unwrap());
        assert_eq!(s.thumb(c).unwrap().as_deref(), Some(&b"thumb"[..]));
        // Move b to channel 1: it goes first there and leaves channel 0.
        assert!(s.move_clip(b, 1).unwrap());
        assert!(!s.move_clip(999, 1).unwrap());
        assert_eq!(ids(0), [a]);
        assert_eq!(ids(1), [b, x, c, y]);
        assert_eq!(s.list_channel(1).unwrap()[0].channel, 1);
        // Moving within a channel moves the clip to the front.
        assert!(s.move_clip(y, 1).unwrap());
        assert_eq!(ids(1), [y, x, b, c]);
        // Delete all deletes fixed clips too, with their formats.
        let mut gone = s.clear_channel(1).unwrap();
        gone.sort();
        assert_eq!(gone, {
            let mut v = vec![b, c, x, y];
            v.sort();
            v
        });
        assert_eq!(ids(1), Vec::<i64>::new());
        assert_eq!(s.db.query_i64("SELECT count(*) FROM thumb").unwrap(), 1);
        assert_eq!(s.db.query_i64("SELECT count(*) FROM clip_format").unwrap(), 1);
    }

    #[test]
    fn edit_clip_keeps_its_place_and_marks() {
        let t = TempDir::new("edit");
        let s = Store::open(&t.db()).unwrap();
        let a = s.add(0, &clip("a", 1)).unwrap().id;
        let b = s.add(0, &clip("b", 2)).unwrap().id;
        s.set_fixed(a, true).unwrap();
        s.set_tags(a, "t").unwrap();
        let edited = crate::capture::text_clip("new text", 99);
        let m = s.edit_clip(a, &edited).unwrap().unwrap();
        assert_eq!((m.id, m.fixed, m.tags.as_str(), m.created_utc), (a, true, "t", 1));
        assert_eq!((m.preview.as_str(), m.hash, m.size), ("new text", edited.hash, edited.size));
        assert_eq!(m.source_exe.as_deref(), Some("notepad.exe"));
        assert_eq!(s.ids(), [b, a]);
        // The old formatting is gone with the old text.
        assert_eq!(s.payload(a).unwrap().unwrap(), Payload { text: Some("new text".into()), formats: vec![] });
        // An image replaces its picture.
        let img = NewClip {
            kind: Kind::Image,
            text: None,
            formats: vec![("PNG".into(), b"png2".to_vec())],
            thumb: Some(b"t2".to_vec()),
            ..clip("Image", 5)
        };
        let m = s.edit_clip(b, &img).unwrap().unwrap();
        assert_eq!(m.kind, Kind::Image);
        assert_eq!(s.thumb(b).unwrap().as_deref(), Some(&b"t2"[..]));
        assert_eq!(s.edit_clip(999, &img).unwrap(), None);
        assert_eq!(s.clip_meta(999).unwrap(), None);
    }

    #[test]
    fn set_order_swap_and_delete_channels() {
        let t = TempDir::new("organize");
        let s = Store::open(&t.db()).unwrap();
        s.add_channel(1, "one").unwrap();
        s.add_channel(2, "two").unwrap();
        s.add_channel(3, "three").unwrap();
        let a = s.add(0, &clip("a", 1)).unwrap().id;
        let b = s.add(0, &clip("b", 2)).unwrap().id;
        let c = s.add(0, &clip("c", 3)).unwrap().id;
        assert!(s.set_order(0, &[a, c, b]).unwrap());
        assert_eq!(s.ids(), [a, c, b]);
        assert!(!s.set_order(0, &[a, c]).unwrap(), "every clip of the channel");
        assert!(!s.set_order(0, &[a, c, 999]).unwrap());
        assert_eq!(s.ids(), [a, c, b]);

        let x = s.add(1, &clip("x", 4)).unwrap().id;
        let y = s.add(2, &clip("y", 5)).unwrap().id;
        let z = s.add(3, &clip("z", 6)).unwrap().id;
        s.swap_channels(1, 2).unwrap();
        let names = || s.channels().unwrap().into_iter().map(|(_, n)| n).collect::<Vec<_>>();
        assert_eq!(names(), ["Default", "two", "one", "three"]);
        let ids = |ch| s.list_channel(ch).unwrap().iter().map(|m| m.id).collect::<Vec<_>>();
        assert_eq!((ids(1), ids(2)), (vec![y], vec![x]));
        assert_eq!(s.list_channel(1).unwrap()[0].channel, 1);

        // Deleting channel 1 ("two") deletes y; the later ones move down.
        assert_eq!(s.delete_channel(1).unwrap(), [y]);
        assert_eq!(names(), ["Default", "one", "three"]);
        assert_eq!((ids(1), ids(2)), (vec![x], vec![z]));
        assert_eq!(s.channels().unwrap().last().unwrap().0, 2);
        assert_eq!(s.payload(y).unwrap(), None);
        // The last channel.
        assert_eq!(s.delete_channel(2).unwrap(), [z]);
        assert_eq!(names(), ["Default", "one"]);
        assert!(s.delete_channel(0).is_err());
        assert_eq!(ids(0).len(), 3);
    }

    #[test]
    fn new_database_has_default_channel_and_no_clips() {
        let t = TempDir::new("new");
        let s = Store::open(&t.db()).unwrap();
        assert_eq!(s.channel_name(0).unwrap(), "Default");
        assert!(s.list_channel(0).unwrap().is_empty());
        assert_eq!(s.newest(0).unwrap(), None);
        assert_eq!(s.db.query_i64("PRAGMA user_version").unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn add_list_and_reopen() {
        let t = TempDir::new("add");
        {
            let s = Store::open(&t.db()).unwrap();
            let a = s.add(0, &clip("alpha", 1000)).unwrap();
            let b = s.add(0, &clip("beta", 2000)).unwrap();
            assert!(b.id > a.id);
            assert_eq!(s.newest(0).unwrap(), Some((b.id, b.hash)));
            let list = s.list_channel(0).unwrap();
            assert_eq!(list, vec![b.clone(), a.clone()]);
            assert_eq!(s.db.query_i64("SELECT count(*) FROM clip_format").unwrap(), 2);
        }
        // Reopening keeps everything and doesn't migrate again.
        let s = Store::open(&t.db()).unwrap();
        let list = s.list_channel(0).unwrap();
        assert_eq!(list.iter().map(|c| c.preview.as_str()).collect::<Vec<_>>(), ["beta", "alpha"]);
        assert_eq!(list[0].source_exe.as_deref(), Some("notepad.exe"));
        assert_eq!(list[0].created_utc, 2000);
    }

    #[test]
    fn payload_and_delete() {
        let t = TempDir::new("delete");
        let s = Store::open(&t.db()).unwrap();
        let a = s.add(0, &clip("alpha", 1)).unwrap();
        let b = s.add(0, &clip("beta", 2)).unwrap();
        let p = s.payload(a.id).unwrap().unwrap();
        assert_eq!(p.text.as_deref(), Some("alpha"));
        assert_eq!(p.formats, vec![("CF_16".to_string(), vec![9, 4, 0, 0])]);

        // A second connection reads what the first wrote (the app's UI thread does this).
        let r = Store::open_read_only(&t.db()).unwrap();
        assert_eq!(r.payload(b.id).unwrap().unwrap().text.as_deref(), Some("beta"));

        assert!(s.delete_clip(b.id).unwrap());
        assert!(!s.delete_clip(b.id).unwrap());
        assert_eq!(s.payload(b.id).unwrap(), None);
        assert_eq!(r.payload(b.id).unwrap(), None);
        assert_eq!(s.list_channel(0).unwrap(), vec![a.clone()]);
        assert_eq!(s.newest(0).unwrap(), Some((a.id, a.hash)));
        assert_eq!(s.db.query_i64("SELECT count(*) FROM clip_format").unwrap(), 1);
        // A new clip after a delete is still the newest.
        let c = s.add(0, &clip("gamma", 3)).unwrap();
        assert_eq!(s.list_channel(0).unwrap()[0].id, c.id);
    }

    #[test]
    fn update_formats_replaces_formatting() {
        let t = TempDir::new("update");
        let s = Store::open(&t.db()).unwrap();
        let a = s.add(0, &clip("same", 1)).unwrap();
        let bold = NewClip {
            formats: vec![("Rich Text Format".into(), b"{\\b same}".to_vec()), ("CF_16".into(), vec![9, 4, 0, 0])],
            size: 99,
            source_exe: Some("WINWORD.EXE".into()),
            ..clip("same", 2)
        };
        assert!(s.update_formats(a.id, &bold).unwrap());
        assert!(!s.update_formats(a.id, &bold).unwrap(), "nothing new the second time");
        assert!(!s.update_formats(a.id + 1, &bold).unwrap(), "no such clip");
        let p = s.payload(a.id).unwrap().unwrap();
        assert_eq!(p.text.as_deref(), Some("same"));
        assert_eq!(p.formats, bold.formats);
        let m = &s.list_channel(0).unwrap()[0];
        assert_eq!((m.id, m.size, m.source_exe.as_deref()), (a.id, 99, Some("WINWORD.EXE")));
        assert_eq!(m.created_utc, 1);
    }

    #[test]
    fn trim_keeps_the_newest_and_fixed_clips() {
        let t = TempDir::new("trim");
        let s = Store::open(&t.db()).unwrap();
        let ids: Vec<i64> = (0..6).map(|i| s.add(0, &clip(&format!("c{i}"), i)).unwrap().id).collect();
        assert_eq!(s.trim_channel(0, 10).unwrap(), []);
        // The second-oldest is fixed: it stays, but counts toward the limit.
        s.db.exec(&format!("UPDATE clip SET fixed = 1 WHERE id = {}", ids[1])).unwrap();
        let mut gone = s.trim_channel(0, 3).unwrap();
        gone.sort();
        assert_eq!(gone, [ids[0], ids[2]]);
        let left: Vec<i64> = s.list_channel(0).unwrap().iter().map(|c| c.id).collect();
        assert_eq!(left, [ids[5], ids[4], ids[3], ids[1]]);
        assert_eq!(s.db.query_i64("SELECT count(*) FROM clip_format").unwrap(), 4);
        // keep = 0 deletes every clip that isn't fixed.
        assert_eq!(s.trim_channel(0, 0).unwrap().len(), 3);
        assert_eq!(s.list_channel(0).unwrap().len(), 1);
    }

    #[test]
    fn thumbnails() {
        let t = TempDir::new("thumb");
        let s = Store::open(&t.db()).unwrap();
        let image = |png: &[u8], thumb: Option<&[u8]>| NewClip {
            kind: Kind::Image,
            text: None,
            formats: vec![("PNG".to_string(), png.to_vec())],
            thumb: thumb.map(<[u8]>::to_vec),
            ..clip("img", 1)
        };
        let big = s.add(0, &image(b"big png", Some(b"small png"))).unwrap();
        let small = s.add(0, &image(b"only png", None)).unwrap();
        let text = s.add(0, &clip("text", 2)).unwrap();
        assert_eq!(s.thumb(big.id).unwrap().as_deref(), Some(&b"small png"[..]));
        assert_eq!(s.thumb(small.id).unwrap().as_deref(), Some(&b"only png"[..]));
        assert_eq!(s.thumb(text.id).unwrap(), None);
        assert_eq!(s.payload(big.id).unwrap().unwrap().formats, vec![("PNG".to_string(), b"big png".to_vec())]);
        assert!(s.delete_clip(big.id).unwrap());
        assert_eq!(s.thumb(big.id).unwrap(), None);
        assert_eq!(s.db.query_i64("SELECT count(*) FROM thumb").unwrap(), 0);
    }

    #[test]
    fn version_1_database_gets_the_history_table() {
        let t = TempDir::new("migrate");
        {
            let db = Db::open(&t.db(), Access::ReadWriteCreate).unwrap();
            db.exec(SCHEMA_V1).unwrap();
            db.exec("PRAGMA user_version = 1").unwrap();
            db.exec("INSERT INTO clip(channel_id, ord, created_utc, kind, size, preview, hash) VALUES(0, 1, 0, 0, 1, 'x', x'00')")
                .unwrap();
        }
        let s = Store::open(&t.db()).unwrap();
        assert_eq!(s.db.query_i64("PRAGMA user_version").unwrap(), SCHEMA_VERSION);
        assert_eq!(s.list_channel(0).unwrap().len(), 1, "clips survive");
        assert_eq!(s.history_stats().unwrap(), (0, 0));
    }

    #[test]
    fn version_2_database_gets_limits_and_expiry() {
        let t = TempDir::new("migrate3");
        {
            let db = Db::open(&t.db(), Access::ReadWriteCreate).unwrap();
            db.exec(SCHEMA_V1).unwrap();
            db.exec(SCHEMA_V2).unwrap();
            db.exec("PRAGMA user_version = 2").unwrap();
            db.exec("INSERT INTO channel(id, name, position, max_clips) VALUES(1, 'work', 1, 7)").unwrap();
            db.exec("INSERT INTO clip(channel_id, ord, created_utc, kind, size, preview, hash) VALUES(1, 1, 0, 0, 1, 'x', x'00')")
                .unwrap();
        }
        let s = Store::open(&t.db()).unwrap();
        assert_eq!(s.db.query_i64("PRAGMA user_version").unwrap(), 3);
        let clips = s.list_channel(1).unwrap();
        assert_eq!((clips.len(), clips[0].expires_utc), (1, None), "clips survive");
        assert_eq!(s.channel_limits().unwrap()[1], Limits { max_clips: 7, max_age_days: 0 });
    }

    #[test]
    fn secure_delete_and_checkpoint() {
        let t = TempDir::new("secure");
        let s = Store::open(&t.db()).unwrap();
        assert!(s.secure_delete(), "SQLite {} refuses secure_delete", sqlite::version().unwrap());
        s.add(0, &clip("marker-7f3a", 1)).unwrap();
        // In the database file itself, not only in the log.
        assert!(s.checkpoint().unwrap());
        assert!(std::fs::read(t.db()).unwrap().windows(11).any(|w| w == b"marker-7f3a"));
        s.clear_all().unwrap();
        assert!(s.checkpoint().unwrap());
        assert_eq!(std::fs::metadata(t.0.join("clipjump-rs.db-wal")).map(|m| m.len()).unwrap_or(0), 0);
        let bytes = std::fs::read(t.db()).unwrap();
        assert!(!bytes.windows(11).any(|w| w == b"marker-7f3a"), "deleted text is gone from the file");
    }

    #[test]
    fn channel_limits_follow_their_channel() {
        let t = TempDir::new("limits");
        let s = Store::open(&t.db()).unwrap();
        for i in 1..=3 {
            s.add_channel(i, &i.to_string()).unwrap();
        }
        assert_eq!(s.channel_limits().unwrap(), vec![Limits::default(); 4]);
        assert!(s.set_channel_limits(2, Limits { max_clips: 5, max_age_days: 9 }).unwrap());
        assert!(!s.set_channel_limits(7, Limits { max_clips: 5, max_age_days: 9 }).unwrap());
        s.swap_channels(1, 2).unwrap();
        assert_eq!(s.channel_limits().unwrap()[1], Limits { max_clips: 5, max_age_days: 9 });
        assert!(s.channel_limits().unwrap()[2].is_none());
        s.delete_channel(2).unwrap();
        s.delete_channel(1).unwrap();
        assert_eq!(s.channel_limits().unwrap(), vec![Limits::default(); 2]);
        // 0 means none and is stored as NULL.
        s.set_channel_limits(1, Limits { max_clips: 3, max_age_days: 0 }).unwrap();
        s.set_channel_limits(1, Limits::default()).unwrap();
        assert_eq!(s.db.query_i64("SELECT count(*) FROM channel WHERE max_clips IS NULL").unwrap(), 2);
    }

    #[test]
    fn age_limit_session_and_delete_all() {
        let t = TempDir::new("age");
        let s = Store::open(&t.db()).unwrap();
        s.add_channel(1, "1").unwrap();
        let ids: Vec<i64> = (0..4).map(|i| s.add(0, &clip(&format!("c{i}"), i * 10)).unwrap().id).collect();
        let other = s.add(1, &clip("other", 0)).unwrap().id;
        s.set_fixed(ids[0], true).unwrap();
        // Older than 25: c0 (fixed, stays), c1, c2; channel 1 isn't touched.
        let mut gone = s.trim_age(0, 25).unwrap();
        gone.sort();
        assert_eq!(gone, [ids[1], ids[2]]);
        assert_eq!(s.list_channel(1).unwrap().len(), 1);
        // keep_session = false: channel 0 keeps only its fixed clips.
        assert_eq!(s.clear_unfixed(0).unwrap(), [ids[3]]);
        assert_eq!(s.list_channel(0).unwrap().iter().map(|c| c.id).collect::<Vec<_>>(), [ids[0]]);
        // Delete all clips: fixed ones too, every channel; the channels stay.
        let mut all = s.clear_all().unwrap();
        all.sort();
        assert_eq!(all, [ids[0], other]);
        assert_eq!(s.channels().unwrap().len(), 2);
        assert_eq!(s.db.query_i64("SELECT count(*) FROM clip_format").unwrap(), 0);
    }

    #[test]
    fn sensitive_clips_expire_unless_fixed() {
        let t = TempDir::new("expire");
        let s = Store::open(&t.db()).unwrap();
        s.add_channel(1, "1").unwrap();
        let (a, _) = s.add_clip(0, &clip("a", 1), Some(100)).unwrap();
        let (b, _) = s.add_clip(0, &clip("b", 2), Some(200)).unwrap();
        let c = s.add(0, &clip("c", 3)).unwrap();
        assert_eq!(a.expires_utc, Some(100));
        assert_eq!(s.list_channel(0).unwrap()[2].expires_utc, Some(100), "stored");
        // A copy keeps the time; a move keeps it too.
        let copy = s.copy_clip(a.id, 1).unwrap().unwrap();
        assert_eq!(s.clip_meta(copy).unwrap().unwrap().expires_utc, Some(100));
        s.set_fixed(b.id, true).unwrap();
        assert_eq!(s.delete_expired(99).unwrap(), Vec::<i64>::new());
        let mut gone = s.delete_expired(500).unwrap();
        gone.sort();
        assert_eq!(gone, [a.id, copy], "b is fixed, c never expires");
        s.set_fixed(b.id, false).unwrap();
        assert_eq!(s.delete_expired(500).unwrap(), [b.id]);
        assert_eq!(s.list_channel(0).unwrap().iter().map(|m| m.id).collect::<Vec<_>>(), [c.id]);
    }

    fn history(text: &str, t: i64) -> NewHistory {
        NewHistory {
            created_utc: t,
            kind: Kind::Text,
            preview: text.into(),
            text: Some(text.into()),
            data: None,
            source_exe: Some("notepad.exe".into()),
        }
    }

    #[test]
    fn history_add_list_payload_delete_and_trim() {
        let t = TempDir::new("history");
        let s = Store::open(&t.db()).unwrap();
        let a = s.add_history(&history("alpha", 10)).unwrap();
        let files = NewHistory { kind: Kind::Files, data: Some(vec![1, 2, 3]), ..history("C:\\a.txt", 20) };
        let b = s.add_history(&files).unwrap();
        let c = s.add_history(&history("gamma", 30)).unwrap();
        let rows = s.list_history(0).unwrap();
        assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), [a, b, c]);
        assert_eq!((rows[0].size, rows[0].text.as_deref()), (5, Some("alpha")));
        assert_eq!((rows[1].kind, rows[1].size), (Kind::Files, 11));
        assert_eq!(s.list_history(b).unwrap().len(), 1, "only newer ones");
        assert_eq!(s.history_stats().unwrap(), (3, 21));
        assert_eq!(s.history_times().unwrap(), [10, 20, 30]);

        let (kind, p) = s.history_payload(a).unwrap().unwrap();
        assert_eq!((kind, p.text.as_deref(), p.formats.len()), (Kind::Text, Some("alpha"), 0));
        let (kind, p) = s.history_payload(b).unwrap().unwrap();
        assert_eq!((kind, p.text, p.formats[0].1.clone()), (Kind::Files, None, vec![1, 2, 3]));
        assert_eq!(s.history_payload(999).unwrap(), None);

        // A read-only connection sees it (the History window reads that way).
        let r = Store::open_read_only(&t.db()).unwrap();
        assert_eq!(r.list_history(0).unwrap().len(), 3);

        assert_eq!(s.delete_history(&[b, 999]).unwrap(), 1);
        assert_eq!(s.trim_history(model::history_cutoff(30 + model::DAY_MS, 1)).unwrap(), 1);
        assert_eq!(s.list_history(0).unwrap().iter().map(|r| r.id).collect::<Vec<_>>(), [c]);
        assert_eq!(s.trim_history(model::history_cutoff(0, 0)).unwrap(), 1);
        assert_eq!(s.history_stats().unwrap(), (0, 0));
        // Deleting clips leaves history alone, and the other way round.
        s.add_history(&history("kept", 1)).unwrap();
        let clip_id = s.add(0, &clip("kept", 1)).unwrap().id;
        s.delete_clip(clip_id).unwrap();
        assert_eq!(s.history_stats().unwrap().0, 1);
    }

    #[test]
    fn edit_history_text() {
        let t = TempDir::new("edithistory");
        let s = Store::open(&t.db()).unwrap();
        let id = s.add_history(&history("old", 1)).unwrap();
        assert!(s.edit_history(id, "new").unwrap());
        let row = s.list_history(0).unwrap().remove(0);
        assert_eq!((row.text.as_deref(), row.preview.as_str(), row.size), (Some("new"), "new", 3));
        assert!(!s.edit_history(999, "x").unwrap());
    }

    #[test]
    fn search_texts_cover_text_preview_and_tags() {
        let t = TempDir::new("search");
        let s = Store::open(&t.db()).unwrap();
        let a = s.add(0, &clip("alpha", 1)).unwrap().id;
        let files = NewClip { kind: Kind::Files, text: None, preview: "1 item\nx.txt".into(), ..clip("f", 2) };
        let b = s.add(0, &files).unwrap().id;
        s.set_tags(a, "work").unwrap();
        let mut texts = s.search_texts().unwrap();
        texts.sort();
        assert_eq!(texts, [(a, "alpha\nwork".to_string()), (b, "1 item\nx.txt".to_string())]);
    }

    #[test]
    fn format_sizes_list_the_text_and_each_format() {
        let t = TempDir::new("formats");
        let s = Store::open(&t.db()).unwrap();
        let rich = NewClip { formats: vec![("HTML Format".into(), vec![0; 300])], ..clip("abc", 1) };
        let a = s.add(0, &rich).unwrap().id;
        assert_eq!(s.format_sizes(a).unwrap(), Some(vec![("CF_13".to_string(), 8), ("HTML Format".to_string(), 300)]));
        let files = NewClip { kind: Kind::Files, text: None, preview: "x".into(), ..clip("f", 2) };
        let b = s.add(0, &files).unwrap().id;
        assert_eq!(s.format_sizes(b).unwrap(), Some(vec![("CF_16".to_string(), 4)]));
        assert_eq!(s.format_sizes(999).unwrap(), None);
    }

    #[test]
    fn read_only_sees_writes_from_the_open_writer() {
        let t = TempDir::new("ro");
        let w = Store::open(&t.db()).unwrap();
        w.add(0, &clip("one", 1)).unwrap();
        let r = Store::open_read_only(&t.db()).unwrap();
        assert_eq!(r.list_channel(0).unwrap().len(), 1);
        w.add(0, &clip("two", 2)).unwrap();
        assert_eq!(r.list_channel(0).unwrap().len(), 2);
        assert!(r.add_clip(0, &clip("three", 3), None).is_err());
    }

    #[test]
    fn read_only_after_clean_close() {
        let t = TempDir::new("ro-closed");
        Store::open(&t.db()).unwrap().add(0, &clip("one", 1)).unwrap();
        let r = Store::open_read_only(&t.db()).unwrap();
        assert_eq!(r.list_channel(0).unwrap().len(), 1);
    }

    #[test]
    fn newer_schema_is_refused() {
        let t = TempDir::new("newer");
        Store::open(&t.db()).unwrap().db.exec("PRAGMA user_version = 99").unwrap();
        let e = Store::open(&t.db()).err().unwrap();
        assert!(e.msg.contains("newer"), "{e}");
        assert!(Store::open_read_only(&t.db()).is_err());
    }

    #[test]
    fn read_only_refuses_a_foreign_database() {
        let t = TempDir::new("foreign");
        Db::open(&t.db(), Access::ReadWriteCreate).unwrap().exec("CREATE TABLE x(y)").unwrap();
        assert!(Store::open_read_only(&t.db()).is_err());
    }

    /// What `secure_delete` costs: 1,000 captures of 4 KB that each push the
    /// oldest clip out. Run by hand with `--ignored --nocapture`.
    #[test]
    #[ignore]
    fn secure_delete_cost() {
        let text = "x".repeat(4000);
        for on in [false, true, false, true] {
            let t = TempDir::new("cost");
            let s = Store::open(&t.db()).unwrap();
            if !on {
                s.db.exec("PRAGMA secure_delete = OFF").unwrap();
            }
            let start = std::time::Instant::now();
            for i in 0..1000 {
                s.add(0, &clip(&format!("{i}{text}"), i)).unwrap();
                s.trim_channel(0, 100).unwrap();
            }
            eprintln!("secure_delete {}: {} ms", if on { "on " } else { "off" }, start.elapsed().as_millis());
        }
    }

    /// The child half of `survives_crash_mid_transaction`: does nothing unless
    /// started by it.
    #[test]
    #[ignore]
    fn crash_child() {
        let Some(path) = std::env::var_os("CLIPJUMP_RS_CRASH_DB") else { return };
        let s = Store::open(Path::new(&path)).unwrap();
        s.db.exec("BEGIN IMMEDIATE").unwrap();
        s.db.exec("INSERT INTO clip(channel_id, ord, created_utc, kind, size, preview, hash) VALUES(0, 99, 0, 0, 0, 'x', x'00')")
            .unwrap();
        eprintln!("CRASH-CHILD-ABORTING");
        // Die with the transaction open: no rollback, no close.
        std::process::abort();
    }

    #[test]
    fn survives_crash_mid_transaction() {
        let t = TempDir::new("crash");
        Store::open(&t.db()).unwrap().add(0, &clip("kept", 1)).unwrap();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "store::tests::crash_child", "--ignored", "--nocapture"])
            .env("CLIPJUMP_RS_CRASH_DB", t.db())
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("CRASH-CHILD-ABORTING") && !out.status.success(),
            "child did not crash as planned: {stderr}"
        );
        let s = Store::open(&t.db()).unwrap();
        assert_eq!(s.db.query_i64("SELECT count(*) FROM clip").unwrap(), 1);
        let mut st = s.db.prepare("PRAGMA integrity_check").unwrap();
        assert!(st.step().unwrap());
        assert_eq!(st.col_text(0).as_deref(), Some("ok"));
    }
}
