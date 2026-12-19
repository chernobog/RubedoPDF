#![allow(dead_code)]
use rusqlite::{params, Connection, Result};
use std::path::Path;

pub struct TabState {
    pub file_path: String,
    pub current_page: usize,
    pub continuous_mode: bool,
    pub scale_mode: usize, // 0 = ScaleFactor, 1 = FitWidth, 2 = FitPage
    pub scale_factor: f64,
    pub rotation: i32,
    /// `ViewMode::to_db()` value (0 single, 1 facing, 2 book).
    pub view_mode: i32,
}

pub struct Bookmark {
    pub file_path: String,
    pub page: usize,
    pub label: String,
    pub comment: String,
    pub modified: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Annotation {
    pub id: i64,
    pub file_path: String,
    pub page: usize,
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
    pub note: String,
}

pub struct PerFileSettings {
    pub file_path: String,
    pub current_page: usize,
    pub continuous_mode: bool,
    pub scale_mode: usize,
    pub scale_factor: f64,
    pub rotation: i32,
    /// `ViewMode::to_db()` value (0 single, 1 facing, 2 book).
    pub view_mode: i32,
}

pub struct DatabaseManager {
    conn: Connection,
}

impl DatabaseManager {
    /// Opens/Creates the SQLite database in the application's configuration directory.
    pub fn open<P: AsRef<Path>>(db_path: P) -> Result<Self> {
        let db_path = db_path.as_ref();
        if let Some(parent) = db_path.parent() {
            let _ = std::fs::create_dir_all(parent);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
            }
        }
        let conn = Connection::open(db_path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(db_path, std::fs::Permissions::from_mode(0o600));
        }
        let manager = Self { conn };
        manager.init_schemas()?;
        Ok(manager)
    }

    fn init_schemas(&self) -> Result<()> {
        // Tab session schema
        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS tabs (
                file_path TEXT,
                tab_index INTEGER,
                current_page INTEGER,
                continuous_mode INTEGER,
                scale_mode INTEGER,
                scale_factor REAL,
                rotation INTEGER,
                PRIMARY KEY (tab_index)
            )",
            [],
        )?;

        // Additive migration for databases created before view modes existed.
        // ADD COLUMN never touches existing rows.
        let has_view_mode = self
            .conn
            .prepare("SELECT 1 FROM pragma_table_info('tabs') WHERE name = 'view_mode'")?
            .exists([])?;
        if !has_view_mode {
            self.conn.execute("ALTER TABLE tabs ADD COLUMN view_mode INTEGER NOT NULL DEFAULT 0", [])?;
        }

        // Bookmarks schema
        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS bookmarks (
                file_path TEXT,
                page INTEGER,
                label TEXT,
                comment TEXT,
                modified TEXT,
                PRIMARY KEY (file_path, page)
            )",
            [],
        )?;

        // Per-file settings schema
        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS per_file_settings (
                file_path TEXT PRIMARY KEY,
                last_used INTEGER,
                current_page INTEGER,
                continuous_mode INTEGER,
                scale_mode INTEGER,
                scale_factor REAL,
                rotation INTEGER
            )",
            [],
        )?;

        let has_pfs_view_mode = self
            .conn
            .prepare("SELECT 1 FROM pragma_table_info('per_file_settings') WHERE name = 'view_mode'")?
            .exists([])?;
        if !has_pfs_view_mode {
            self.conn.execute(
                "ALTER TABLE per_file_settings ADD COLUMN view_mode INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }

        // Annotations schema
        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS annotations (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                file_path TEXT NOT NULL,
                page INTEGER NOT NULL,
                u0 REAL NOT NULL,
                v0 REAL NOT NULL,
                u1 REAL NOT NULL,
                v1 REAL NOT NULL,
                note TEXT NOT NULL
            )",
            [],
        )?;

        Ok(())
    }

    // --- Tab Session Queries ---

    /// Replaces the saved session atomically: a crash mid-write keeps the previous session.
    pub fn save_tabs(&self, tabs: &[TabState]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM tabs", [])?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO tabs (file_path, tab_index, current_page, continuous_mode, scale_mode, scale_factor, rotation, view_mode)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"
            )?;
            for (index, tab) in tabs.iter().enumerate() {
                stmt.execute(params![
                    tab.file_path,
                    index as i64,
                    tab.current_page as i64,
                    tab.continuous_mode as i32,
                    tab.scale_mode as i64,
                    tab.scale_factor,
                    tab.rotation,
                    tab.view_mode
                ])?;
            }
        }
        tx.commit()
    }

    pub fn load_tabs(&self) -> Result<Vec<TabState>> {
        let mut stmt = self.conn.prepare(
            "SELECT file_path, current_page, continuous_mode, scale_mode, scale_factor, rotation, view_mode
             FROM tabs ORDER BY tab_index"
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(TabState {
                file_path: row.get(0)?,
                current_page: row.get::<_, i64>(1)? as usize,
                continuous_mode: row.get::<_, i32>(2)? != 0,
                scale_mode: row.get::<_, i64>(3)? as usize,
                scale_factor: row.get(4)?,
                rotation: row.get(5)?,
                view_mode: row.get(6)?,
            })
        })?;

        let mut results = Vec::new();
        for r in rows {
            results.push(r?);
        }
        Ok(results)
    }

    // --- Bookmark Queries ---

    pub fn add_bookmark(&self, bookmark: &Bookmark) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO bookmarks (file_path, page, label, comment, modified)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                bookmark.file_path,
                bookmark.page as i64,
                bookmark.label,
                bookmark.comment,
                bookmark.modified
            ],
        )?;
        Ok(())
    }

    pub fn delete_bookmark(&self, file_path: &str, page: usize) -> Result<()> {
        self.conn.execute(
            "DELETE FROM bookmarks WHERE file_path = ?1 AND page = ?2",
            params![file_path, page as i64],
        )?;
        Ok(())
    }

    pub fn add_annotation(
        &self,
        file_path: &str,
        page: usize,
        u0: f32,
        v0: f32,
        u1: f32,
        v1: f32,
        note: &str,
    ) -> Result<Annotation> {
        self.conn.execute(
            "INSERT INTO annotations (file_path, page, u0, v0, u1, v1, note)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![file_path, page as i64, u0 as f64, v0 as f64, u1 as f64, v1 as f64, note],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(Annotation {
            id,
            file_path: file_path.to_string(),
            page,
            u0,
            v0,
            u1,
            v1,
            note: note.to_string(),
        })
    }

    pub fn load_annotations(&self, file_path: &str) -> Result<Vec<Annotation>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, page, u0, v0, u1, v1, note FROM annotations
             WHERE file_path = ?1 ORDER BY page ASC, id ASC",
        )?;
        let rows = stmt.query_map(params![file_path], |row| {
            Ok(Annotation {
                id: row.get(0)?,
                file_path: file_path.to_string(),
                page: row.get::<_, i64>(1)? as usize,
                u0: row.get::<_, f64>(2)? as f32,
                v0: row.get::<_, f64>(3)? as f32,
                u1: row.get::<_, f64>(4)? as f32,
                v1: row.get::<_, f64>(5)? as f32,
                note: row.get(6)?,
            })
        })?;
        let mut result = Vec::new();
        for a in rows {
            result.push(a?);
        }
        Ok(result)
    }

    pub fn delete_annotation(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM annotations WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn load_bookmarks(&self, file_path: &str) -> Result<Vec<Bookmark>> {
        let mut stmt = self.conn.prepare(
            "SELECT page, label, comment, modified FROM bookmarks WHERE file_path = ?1 ORDER BY page"
        )?;
        let rows = stmt.query_map(params![file_path], |row| {
            Ok(Bookmark {
                file_path: file_path.to_string(),
                page: row.get::<_, i64>(0)? as usize,
                label: row.get(1)?,
                comment: row.get(2)?,
                modified: row.get(3)?,
            })
        })?;

        let mut results = Vec::new();
        for r in rows {
            results.push(r?);
        }
        Ok(results)
    }

    // --- Per-File Preferences ---

    pub fn save_per_file_settings(&self, settings: &PerFileSettings) -> Result<()> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64;

        self.conn.execute(
            "INSERT OR REPLACE INTO per_file_settings (file_path, last_used, current_page, continuous_mode, scale_mode, scale_factor, rotation, view_mode)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                settings.file_path,
                now,
                settings.current_page as i64,
                settings.continuous_mode as i32,
                settings.scale_mode as i64,
                settings.scale_factor,
                settings.rotation,
                settings.view_mode
            ],
        )?;
        Ok(())
    }

    pub fn load_per_file_settings(&self, file_path: &str) -> Result<Option<PerFileSettings>> {
        let mut stmt = self.conn.prepare(
            "SELECT current_page, continuous_mode, scale_mode, scale_factor, rotation, view_mode
             FROM per_file_settings WHERE file_path = ?1"
        )?;
        let mut rows = stmt.query_map(params![file_path], |row| {
            Ok(PerFileSettings {
                file_path: file_path.to_string(),
                current_page: row.get::<_, i64>(0)? as usize,
                continuous_mode: row.get::<_, i32>(1)? != 0,
                scale_mode: row.get::<_, i64>(2)? as usize,
                scale_factor: row.get(3)?,
                rotation: row.get(4)?,
                view_mode: row.get(5)?,
            })
        })?;

        if let Some(row) = rows.next() {
            Ok(Some(row?))
        } else {
            Ok(None)
        }
    }

    pub fn recent_files(&self, limit: usize) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT file_path FROM per_file_settings ORDER BY last_used DESC LIMIT ?1"
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| row.get(0))?;
        let mut results = Vec::new();
        for r in rows {
            results.push(r?);
        }
        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_old_tabs_schema_and_round_trips() {
        let path = std::env::temp_dir().join(format!("rubedopdf-test-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            // Pre-view-mode schema with an existing row.
            let conn = Connection::open(&path).unwrap();
            conn.execute(
                "CREATE TABLE tabs (file_path TEXT, tab_index INTEGER, current_page INTEGER, continuous_mode INTEGER,
                 scale_mode INTEGER, scale_factor REAL, rotation INTEGER, PRIMARY KEY (tab_index))",
                [],
            ).unwrap();
            conn.execute("INSERT INTO tabs VALUES ('/old.pdf', 0, 4, 1, 0, 1.5, 0)", []).unwrap();
        }
        let db = DatabaseManager::open(&path).unwrap();
        let old = db.load_tabs().unwrap();
        assert_eq!(old.len(), 1, "existing session must survive migration");
        assert_eq!((old[0].current_page, old[0].view_mode), (4, 0));

        let tab = |p: &str, vm| TabState {
            file_path: p.into(), current_page: 2, continuous_mode: false,
            scale_mode: 0, scale_factor: 1.0, rotation: 90, view_mode: vm,
        };
        db.save_tabs(&[tab("/a.pdf", 2), tab("/b.pdf", 1)]).unwrap();
        let loaded = db.load_tabs().unwrap();
        assert_eq!(loaded.iter().map(|t| (t.file_path.as_str(), t.view_mode, t.rotation)).collect::<Vec<_>>(),
                   vec![("/a.pdf", 2, 90), ("/b.pdf", 1, 90)]);

        // Re-opening must not fail on the already-migrated schema.
        drop(db);
        assert!(DatabaseManager::open(&path).is_ok());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn per_file_settings_migrates_and_orders_recent_files() {
        let path = std::env::temp_dir().join(format!("rubedopdf-test-pfs-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute(
                "CREATE TABLE per_file_settings (file_path TEXT PRIMARY KEY, last_used INTEGER, current_page INTEGER,
                 continuous_mode INTEGER, scale_mode INTEGER, scale_factor REAL, rotation INTEGER)",
                [],
            ).unwrap();
            conn.execute(
                "INSERT INTO per_file_settings VALUES ('/legacy.pdf', 1000, 7, 0, 0, 1.25, 90)",
                [],
            ).unwrap();
        }
        let db = DatabaseManager::open(&path).unwrap();
        let legacy = db.load_per_file_settings("/legacy.pdf").unwrap().unwrap();
        assert_eq!((legacy.current_page, legacy.view_mode, legacy.rotation), (7, 0, 90));

        db.save_per_file_settings(&PerFileSettings {
            file_path: "/first.pdf".into(),
            current_page: 3,
            continuous_mode: false,
            scale_mode: 0,
            scale_factor: 1.5,
            rotation: 180,
            view_mode: 2,
        }).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
        db.save_per_file_settings(&PerFileSettings {
            file_path: "/second.pdf".into(),
            current_page: 9,
            continuous_mode: true,
            scale_mode: 0,
            scale_factor: 2.0,
            rotation: 270,
            view_mode: 1,
        }).unwrap();

        let second = db.load_per_file_settings("/second.pdf").unwrap().unwrap();
        assert_eq!((second.current_page, second.view_mode, second.rotation), (9, 1, 270));
        assert_eq!(second.scale_factor, 2.0);
        assert!(second.continuous_mode);

        let recent = db.recent_files(10).unwrap();
        assert_eq!(recent, vec!["/second.pdf", "/first.pdf", "/legacy.pdf"]);

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn bookmarks_add_load_and_delete() {
        let path = std::env::temp_dir().join(format!("rubedopdf-test-bm-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let db = DatabaseManager::open(&path).unwrap();

        db.add_bookmark(&Bookmark {
            file_path: "/doc.pdf".into(),
            page: 2,
            label: "Page 3".into(),
            comment: String::new(),
            modified: String::new(),
        }).unwrap();
        db.add_bookmark(&Bookmark {
            file_path: "/doc.pdf".into(),
            page: 7,
            label: "Page 8".into(),
            comment: String::new(),
            modified: String::new(),
        }).unwrap();

        let loaded = db.load_bookmarks("/doc.pdf").unwrap();
        assert_eq!(loaded.iter().map(|b| b.page).collect::<Vec<_>>(), vec![2, 7]);

        db.delete_bookmark("/doc.pdf", 2).unwrap();
        let after = db.load_bookmarks("/doc.pdf").unwrap();
        assert_eq!(after.iter().map(|b| b.page).collect::<Vec<_>>(), vec![7]);

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn annotations_add_load_and_delete() {
        let path = std::env::temp_dir().join("rubedopdf_test_annotations.db");
        let _ = std::fs::remove_file(&path);
        let db = DatabaseManager::open(&path).unwrap();
        let a1 = db.add_annotation("doc.pdf", 2, 0.1, 0.2, 0.5, 0.3, "Check this").unwrap();
        let a2 = db.add_annotation("doc.pdf", 0, 0.2, 0.1, 0.8, 0.2, "").unwrap();

        let loaded = db.load_annotations("doc.pdf").unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].id, a2.id);
        assert_eq!(loaded[1].note, "Check this");

        db.delete_annotation(a1.id).unwrap();
        let after = db.load_annotations("doc.pdf").unwrap();
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].id, a2.id);

        let _ = std::fs::remove_file(&path);
    }
}
