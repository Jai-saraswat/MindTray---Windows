use rusqlite::{ffi, Connection, Error, OpenFlags, Result, MAIN_DB};
use std::path::{Path, PathBuf};
use std::time::Duration;

const BUSY_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone)]
pub struct DatabaseGateway {
    path: PathBuf,
}

impl DatabaseGateway {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn open_read_only(&self) -> Result<Connection> {
        let connection = self.open(OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        connection.pragma_update(None, "query_only", true)?;
        Ok(connection)
    }

    pub fn open_read_write(&self) -> Result<Connection> {
        let connection = self.open(OpenFlags::SQLITE_OPEN_READ_WRITE)?;

        if connection.is_readonly(MAIN_DB)? {
            return Err(Error::SqliteFailure(
                ffi::Error::new(ffi::SQLITE_READONLY),
                Some(format!(
                    "MindTray database is read-only: {}",
                    self.path.display()
                )),
            ));
        }

        Ok(connection)
    }

    fn open(&self, flags: OpenFlags) -> Result<Connection> {
        let connection = Connection::open_with_flags(&self.path, flags)?;
        connection.busy_timeout(BUSY_TIMEOUT)?;
        connection.pragma_update(None, "foreign_keys", true)?;
        Ok(connection)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static NEXT_TEST_DIRECTORY_ID: AtomicU64 = AtomicU64::new(0);

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let timestamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let sequence = NEXT_TEST_DIRECTORY_ID.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "mindtray-gateway-{}-{timestamp}-{sequence}",
                std::process::id()
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn read_only_connection_enforces_query_only_and_foreign_keys() {
        let directory = TestDirectory::new();
        let path = directory.0.join("test.sqlite");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE parents (id INTEGER PRIMARY KEY);
             CREATE TABLE children (
                 parent_id INTEGER REFERENCES parents(id)
             );",
        )
        .unwrap();
        drop(conn);

        let gateway = DatabaseGateway::new(&path);
        let conn = gateway.open_read_only().unwrap();
        let query_only: bool = conn
            .pragma_query_value(None, "query_only", |row| row.get(0))
            .unwrap();
        let foreign_keys: bool = conn
            .pragma_query_value(None, "foreign_keys", |row| row.get(0))
            .unwrap();

        assert!(query_only);
        assert!(foreign_keys);
        assert!(conn.execute("INSERT INTO parents VALUES (1)", []).is_err());
        assert_eq!(gateway.path(), path);
    }

    #[test]
    fn read_write_connection_enforces_foreign_keys() {
        let directory = TestDirectory::new();
        let path = directory.0.join("test.sqlite");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE parents (id INTEGER PRIMARY KEY);
             CREATE TABLE children (
                 parent_id INTEGER REFERENCES parents(id)
             );",
        )
        .unwrap();
        drop(conn);

        let conn = DatabaseGateway::new(&path).open_read_write().unwrap();
        let foreign_keys: bool = conn
            .pragma_query_value(None, "foreign_keys", |row| row.get(0))
            .unwrap();

        assert!(foreign_keys);
        assert!(conn
            .execute("INSERT INTO children VALUES (999)", [])
            .is_err());
    }

    #[test]
    fn read_write_connection_does_not_create_missing_database() {
        let directory = TestDirectory::new();
        let path = directory.0.join("missing.sqlite");

        assert!(DatabaseGateway::new(&path).open_read_write().is_err());
        assert!(!path.exists());
    }
}
