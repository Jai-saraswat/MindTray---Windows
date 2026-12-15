// src/MindTray.DataBase/scripts/db_generate_truncate.rs

use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use std::collections::BTreeMap;
use std::env;
use std::error::Error;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
type Schema = BTreeMap<(String, String), SchemaObject>;

#[derive(Debug, PartialEq, Eq)]
struct SchemaObject {
    definition: String,
    columns: Vec<Column>,
}

#[derive(Debug, PartialEq, Eq)]
struct Column {
    name: String,
    data_type: String,
    not_null: bool,
    default: Option<String>,
    primary_key_position: i64,
    hidden: i64,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("Error: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    println!("1. Generate DB");
    println!("2. Truncate DB and recreate schema");
    println!("0. Exit");

    let action = ask("Choose an option: ")?;
    match action.as_str() {
        "" | "0" => return Ok(()),
        "1" | "2" => {}
        _ => return Err("Choose 1, 2, or 0.".into()),
    }

    let project = Path::new(env!("CARGO_MANIFEST_DIR")).canonicalize()?;

    let schema_path = project.join("schema").join("schema.sql");
    let sql = fs::read_to_string(&schema_path)
        .map_err(|error| format!("Could not read {}: {error}", schema_path.display()))?;

    let mut reference = Connection::open_in_memory()?;
    install_schema(&mut reference, &sql)?;
    let expected = read_schema(&reference)?;

    if !expected.keys().any(|(kind, _)| kind == "table") {
        return Err("schema.sql must create at least one table.".into());
    }

    let default_path = project.join(".mindtray").join("mindtray.dev.sqlite");
    let input = ask(&format!("Database path [{}]: ", default_path.display()))?;
    let path = if input.is_empty() {
        default_path
    } else {
        env::current_dir()?.join(input.trim_matches('"'))
    };

    match fs::symlink_metadata(&path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            if action == "2" {
                println!("No database exists at {}.", path.display());
            } else if confirm(&format!(
                "The database doesn't exist. Generate it at {}? [y/N]: ",
                path.display()
            ))? {
                generate_database(&path, &sql)?;
            }
            return Ok(());
        }
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => {}
        Ok(_) => return Err("The database path must point to a regular file.".into()),
        Err(error) => return Err(error.into()),
    }

    inspect_existing_database(&path.canonicalize()?, &action, &sql, &expected)
}

fn inspect_existing_database(
    path: &Path,
    action: &str,
    sql: &str,
    expected: &Schema,
) -> Result<()> {
    println!("The database exists at {}", path.display());

    if !confirm("Compare schema.sql against the existing database? [y/N]: ")? {
        return Ok(());
    }

    let actual = {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        conn.busy_timeout(Duration::from_secs(3))?;
        read_schema(&conn)?
    };

    show_schema_diff(&actual, expected);
    let changed = &actual != expected;

    if action == "1" && !changed {
        return Ok(());
    }

    let prompt = if changed {
        "Schema differs. Truncate all data and replace the schema? [y/N]: "
    } else {
        "Schema matches. Truncate all data and recreate the schema? [y/N]: "
    };

    if !confirm(prompt)? || ask("Close MindTray and type RESET to confirm: ")? != "RESET" {
        println!("Cancelled.");
        return Ok(());
    }

    reset_database(path, sql, &actual, expected)
}

fn ask(prompt: &str) -> Result<String> {
    print!("{prompt}");
    io::stdout().flush()?;

    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    Ok(input.trim().to_owned())
}

fn confirm(prompt: &str) -> Result<bool> {
    Ok(matches!(
        ask(prompt)?.to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}

fn install_schema(conn: &mut Connection, sql: &str) -> Result<()> {
    conn.pragma_update(None, "foreign_keys", true)?;
    let transaction = conn.transaction()?;
    transaction.execute_batch(sql)?;
    check_foreign_keys(&transaction)?;
    transaction.commit()?;
    Ok(())
}

fn check_foreign_keys(conn: &Connection) -> Result<()> {
    let violations: i64 =
        conn.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |row| {
            row.get(0)
        })?;

    if violations != 0 {
        return Err(format!("{violations} foreign-key violation(s) found.").into());
    }

    Ok(())
}

fn generate_database(path: &Path, sql: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    // Create the file exclusively so an existing database cannot be overwritten.
    OpenOptions::new().write(true).create_new(true).open(path)?;

    let result = (|| -> Result<()> {
        let mut conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        install_schema(&mut conn, sql)
    })();

    if let Err(error) = result {
        if let Err(cleanup_error) = fs::remove_file(path) {
            eprintln!("Could not remove the incomplete database: {cleanup_error}");
        }
        return Err(error);
    }

    println!("Created database at {}", path.display());
    Ok(())
}

fn read_schema(conn: &Connection) -> Result<Schema> {
    let mut query = conn.prepare(
        "SELECT type, name, sql
         FROM main.sqlite_schema
         WHERE sql IS NOT NULL AND name NOT GLOB 'sqlite_*'
         ORDER BY type, name",
    )?;

    let objects = query.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;

    let mut schema = Schema::new();

    for object in objects {
        let (kind, name, sql) = object?;
        let columns = if kind == "table" {
            read_columns(conn, &name)?
        } else {
            Vec::new()
        };

        schema.insert(
            (kind, name),
            SchemaObject {
                definition: sql.trim().replace("\r\n", "\n"),
                columns,
            },
        );
    }

    Ok(schema)
}

fn read_columns(conn: &Connection, table: &str) -> Result<Vec<Column>> {
    let mut query = conn.prepare(
        "SELECT name, type, \"notnull\", dflt_value, pk, hidden
         FROM pragma_table_xinfo(?1, 'main')
         ORDER BY cid",
    )?;

    let rows = query.query_map([table], |row| {
        Ok(Column {
            name: row.get(0)?,
            data_type: row.get(1)?,
            not_null: row.get::<_, i64>(2)? != 0,
            default: row.get(3)?,
            primary_key_position: row.get(4)?,
            hidden: row.get(5)?,
        })
    })?;

    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

fn show_schema_diff(actual: &Schema, expected: &Schema) {
    if actual == expected {
        println!("Schema matches.");
        return;
    }

    for key in actual.keys() {
        if !expected.contains_key(key) {
            let (kind, name) = key;
            println!("Extra in database: {kind} {name}");
        }
    }

    for (key, target) in expected {
        let (kind, name) = key;
        let Some(current) = actual.get(key) else {
            println!("Missing from database: {kind} {name}");
            continue;
        };

        if current == target {
            continue;
        }

        println!("Changed {kind}: {name}");

        for column in &current.columns {
            if !target.columns.iter().any(|item| item.name == column.name) {
                println!("  Extra column: {}", column.name);
            }
        }

        for column in &target.columns {
            match current.columns.iter().find(|item| item.name == column.name) {
                None => println!("  Missing column: {}", column.name),
                Some(existing) if existing != column => {
                    println!("  Changed column: {}", column.name);
                    println!("    Database: {existing:?}");
                    println!("    Expected: {column:?}");
                }
                Some(_) => {}
            }
        }

        if current.definition != target.definition {
            println!("  Stored SQL definition differs.");
        }
    }
}

fn reset_database(path: &Path, sql: &str, reviewed: &Schema, expected: &Schema) -> Result<()> {
    let mut conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    conn.busy_timeout(Duration::from_secs(3))?;

    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let backup = path.with_extension(format!("{timestamp}.backup.sqlite"));
    let backup_path = backup.to_str().ok_or("Backup path must be valid UTF-8.")?;

    conn.execute("VACUUM INTO ?1", [backup_path])?;
    println!("Backup created at {}", backup.display());

    // Foreign-key enforcement is connection-local and must be set before BEGIN.
    conn.pragma_update(None, "foreign_keys", false)?;
    let transaction = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;

    if &read_schema(&transaction)? != reviewed {
        return Err("The schema changed after comparison. Reset cancelled.".into());
    }

    // Dropping tables also removes their indexes.
    for object_type in ["trigger", "view", "table"] {
        for (kind, name) in reviewed.keys() {
            if kind == object_type {
                let identifier = name.replace('"', "\"\"");
                transaction.execute_batch(&format!(
                    "DROP {object_type} IF EXISTS main.\"{identifier}\";"
                ))?;
            }
        }
    }

    transaction.execute_batch(sql)?;
    check_foreign_keys(&transaction)?;

    if &read_schema(&transaction)? != expected {
        return Err("The rebuilt schema differs from schema.sql. Reset rolled back.".into());
    }

    transaction.commit()?;
    println!("Database reset at {}", path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let timestamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = env::temp_dir().join(format!(
                "mindtray-db-operations-{}-{timestamp}",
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

    fn schema_sql() -> String {
        let project = Path::new(env!("CARGO_MANIFEST_DIR"));
        fs::read_to_string(project.join("schema").join("schema.sql")).unwrap()
    }

    fn expected_schema(sql: &str) -> Schema {
        let mut reference = Connection::open_in_memory().unwrap();
        install_schema(&mut reference, sql).unwrap();
        read_schema(&reference).unwrap()
    }

    #[test]
    fn generate_creates_schema_and_never_overwrites_existing_database() {
        let directory = TestDirectory::new();
        let path = directory.0.join("nested").join("test.sqlite");
        let sql = schema_sql();
        let expected = expected_schema(&sql);

        generate_database(&path, &sql).unwrap();

        let conn = Connection::open(&path).unwrap();
        assert_eq!(read_schema(&conn).unwrap(), expected);
        conn.execute_batch(
            "CREATE TABLE preserve_me (value TEXT);
             INSERT INTO preserve_me VALUES ('keep');",
        )
        .unwrap();
        drop(conn);

        assert!(generate_database(&path, &sql).is_err());
        let conn = Connection::open(&path).unwrap();
        let preserved: String = conn
            .query_row("SELECT value FROM preserve_me", [], |row| row.get(0))
            .unwrap();
        assert_eq!(preserved, "keep");
    }

    #[test]
    fn reset_backs_up_existing_data_and_recreates_expected_schema() {
        let directory = TestDirectory::new();
        let path = directory.0.join("test.sqlite");
        let sql = schema_sql();
        let expected = expected_schema(&sql);
        generate_database(&path, &sql).unwrap();

        let actual = {
            let conn = Connection::open(&path).unwrap();
            conn.execute(
                "INSERT INTO users (user_id, display_name, created_at_ms)
                 VALUES ('user-1', 'Test user', 1)",
                [],
            )
            .unwrap();
            conn.execute_batch(
                "CREATE TABLE stale_table (value TEXT);
                 INSERT INTO stale_table VALUES ('preserve in backup');",
            )
            .unwrap();
            read_schema(&conn).unwrap()
        };

        reset_database(&path, &sql, &actual, &expected).unwrap();

        let backup = fs::read_dir(&directory.0)
            .unwrap()
            .filter_map(std::result::Result::ok)
            .map(|entry| entry.path())
            .find(|candidate| {
                candidate
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().ends_with(".backup.sqlite"))
            })
            .expect("reset should leave a database backup");

        let backup_conn = Connection::open(backup).unwrap();
        let preserved_user_count: i64 = backup_conn
            .query_row("SELECT count(*) FROM users", [], |row| row.get(0))
            .unwrap();
        let preserved_stale_data: String = backup_conn
            .query_row("SELECT value FROM stale_table", [], |row| row.get(0))
            .unwrap();
        assert_eq!(preserved_user_count, 1);
        assert_eq!(preserved_stale_data, "preserve in backup");

        let reset_conn = Connection::open(&path).unwrap();
        assert_eq!(read_schema(&reset_conn).unwrap(), expected);
        let remaining_users: i64 = reset_conn
            .query_row("SELECT count(*) FROM users", [], |row| row.get(0))
            .unwrap();
        assert_eq!(remaining_users, 0);
    }

    #[test]
    fn reset_aborts_if_schema_changes_after_review() {
        let directory = TestDirectory::new();
        let path = directory.0.join("test.sqlite");
        let sql = schema_sql();
        let expected = expected_schema(&sql);
        generate_database(&path, &sql).unwrap();

        let reviewed = {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("CREATE TABLE first_change (value TEXT);")
                .unwrap();
            read_schema(&conn).unwrap()
        };
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("CREATE TABLE later_change (value TEXT);")
                .unwrap();
        }

        let error = reset_database(&path, &sql, &reviewed, &expected).unwrap_err();
        assert!(error
            .to_string()
            .contains("schema changed after comparison"));

        let conn = Connection::open(&path).unwrap();
        let first_table_exists: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_schema WHERE type = 'table' AND name = 'first_change'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let later_table_exists: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_schema WHERE type = 'table' AND name = 'later_change'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(first_table_exists, 1);
        assert_eq!(later_table_exists, 1);
    }
}
