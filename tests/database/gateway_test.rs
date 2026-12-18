use mindtray_database::{
    thoughts::{
        create_thought, delete_thought, get_thought, list_thoughts, update_thought, CaptureMethod,
        CreateOutcome, CreateThought, DeleteOutcome, ThoughtPage, UpdateOutcome, UpdateThought,
    },
    DatabaseGateway, OperationStatus,
};
use rusqlite::Connection;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

struct TestDatabase {
    directory: PathBuf,
    path: PathBuf,
}

impl TestDatabase {
    fn new() -> Self {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock should be after the Unix epoch")
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "mindtray-gateway-test-{}-{timestamp}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).expect("create temporary database directory");
        let path = directory.join("mindtray-test.sqlite");

        Self { directory, path }
    }

    fn initialize(&self) {
        let connection = Connection::open(&self.path).expect("create temporary SQLite database");
        connection
            .execute_batch(include_str!(
                "../../src/MindTray.DataBase/schema/schema.sql"
            ))
            .expect("apply the MindTray database schema");
        connection
            .execute(
                "INSERT INTO users (user_id, display_name, created_at_ms)
                 VALUES (?1, ?2, ?3)",
                ("sample-user", "Gateway test", 1_i64),
            )
            .expect("insert test user");
    }
}

impl Drop for TestDatabase {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

#[test]
fn gateway_supports_sample_thought_crud_workflow() {
    let database = TestDatabase::new();
    let gateway = DatabaseGateway::new(&database.path);

    println!("[1/7] Verify opening a missing database does not create it");
    assert!(gateway.open_read_write().is_err());
    assert!(!database.path.exists());

    println!("[2/7] Create a disposable database and apply the MindTray schema");
    database.initialize();

    println!("[3/7] Create a thought through the database operation");
    let thought_id = "123e4567-e89b-12d3-a456-426614174000";
    let create_request = CreateThought {
        thought_id,
        user_id: "sample-user",
        title: Some("Gateway smoke test"),
        thought_text: "A sample thought for the gateway test.",
        capture_method: CaptureMethod::Desktop,
        attachments: &[],
    };
    let response = create_thought(
        &gateway,
        "5fdd1af7-e755-4c66-a609-4595bd987355",
        create_request,
    );
    assert_eq!(response.status, OperationStatus::Success);
    assert_eq!(response.code, "THOUGHT_CREATED");
    assert_eq!(response.result, Some(CreateOutcome::Created));

    println!("[4/7] Verify duplicate create is idempotent and read the thought");
    let create_request = CreateThought {
        thought_id,
        user_id: "sample-user",
        title: Some("Gateway smoke test"),
        thought_text: "A sample thought for the gateway test.",
        capture_method: CaptureMethod::Desktop,
        attachments: &[],
    };
    let response = create_thought(
        &gateway,
        "17c71436-6cf4-42d2-b9b4-e201cdd64b36",
        create_request,
    );
    assert_eq!(response.status, OperationStatus::Success);
    assert_eq!(response.code, "THOUGHT_ALREADY_SAVED");
    assert_eq!(response.result, Some(CreateOutcome::AlreadySaved));

    let response = get_thought(
        &gateway,
        "c057ecdc-b598-47df-8ce6-2a7ccb81209b",
        "sample-user",
        thought_id,
    );
    assert_eq!(response.status, OperationStatus::Success);
    assert_eq!(response.code, "THOUGHT_FOUND");
    let detail = response.result.expect("thought should exist");
    assert_eq!(detail.thought.title.as_deref(), Some("Gateway smoke test"));
    assert_eq!(
        detail.thought.thought_text,
        "A sample thought for the gateway test."
    );
    assert_eq!(detail.thought.attachment_count, 0);
    let response = list_thoughts(
        &gateway,
        "029e1c49-80b6-4b79-9a7a-f2dbdd19a018",
        "sample-user",
        ThoughtPage::default(),
    );
    assert_eq!(response.status, OperationStatus::Success);
    assert_eq!(response.code, "THOUGHTS_LISTED");
    assert_eq!(response.result.expect("thought list").len(), 1);

    println!("[5/7] Update the thought and detect a stale revision");
    let response = update_thought(
        &gateway,
        "77e34c2d-023d-472a-bf01-64cc4f0e2868",
        UpdateThought {
            user_id: "sample-user",
            thought_id,
            expected_revision: 1,
            title: Some("Updated gateway test"),
            thought_text: "The thought was updated.",
        },
    );
    assert_eq!(response.status, OperationStatus::Success);
    assert_eq!(response.code, "THOUGHT_UPDATED");
    assert_eq!(
        response.result,
        Some(UpdateOutcome::Updated {
            content_revision: 2
        })
    );

    let response = update_thought(
        &gateway,
        "88e34c2d-023d-472a-bf01-64cc4f0e2868",
        UpdateThought {
            user_id: "sample-user",
            thought_id,
            expected_revision: 1,
            title: Some("Stale update"),
            thought_text: "This revision is stale.",
        },
    );
    assert_eq!(response.status, OperationStatus::Error);
    assert_eq!(response.code, "THOUGHT_REVISION_CONFLICT");
    assert!(response.result.is_none());

    println!("[6/7] Verify the gateway read-only connection and foreign-key enforcement");
    {
        let connection = gateway.open_read_only().expect("open database read-only");
        let query_only: bool = connection
            .pragma_query_value(None, "query_only", |row| row.get(0))
            .expect("read query_only setting");
        let foreign_keys: bool = connection
            .pragma_query_value(None, "foreign_keys", |row| row.get(0))
            .expect("read foreign_keys setting");

        assert!(query_only);
        assert!(foreign_keys);
        assert!(connection
            .execute(
                "UPDATE thoughts SET thought_text = 'must fail' WHERE thought_id = ?1",
                [thought_id],
            )
            .is_err());
    }
    {
        let connection = gateway.open_read_write().expect("open database read-write");
        let foreign_keys: bool = connection
            .pragma_query_value(None, "foreign_keys", |row| row.get(0))
            .expect("read foreign_keys setting");

        assert!(foreign_keys);
        assert!(connection
            .execute(
                "INSERT INTO thoughts (
                    thought_id, user_id, thought_text, capture_method,
                    created_at_ms, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                (
                    "123e4567-e89b-12d3-a456-426614174001",
                    "missing-user",
                    "This must fail.",
                    "desktop",
                    2_i64,
                ),
            )
            .is_err());
    }

    println!("[7/7] Delete the thought and verify it is gone");
    let response = delete_thought(
        &gateway,
        "f8e34c2d-023d-472a-bf01-64cc4f0e2868",
        "sample-user",
        thought_id,
    );
    assert_eq!(response.status, OperationStatus::Success);
    assert_eq!(response.code, "THOUGHT_DELETED");
    assert_eq!(response.result, Some(DeleteOutcome::Deleted));

    let response = get_thought(
        &gateway,
        "98e34c2d-023d-472a-bf01-64cc4f0e2868",
        "sample-user",
        thought_id,
    );
    assert_eq!(response.status, OperationStatus::Success);
    assert_eq!(response.code, "THOUGHT_NOT_FOUND");
    assert!(response.result.is_none());

    let response = delete_thought(
        &gateway,
        "a8e34c2d-023d-472a-bf01-64cc4f0e2868",
        "sample-user",
        thought_id,
    );
    assert_eq!(response.status, OperationStatus::Success);
    assert_eq!(response.code, "THOUGHT_NOT_FOUND");
    assert_eq!(response.result, Some(DeleteOutcome::NotFound));

    println!("Gateway integration test completed successfully.");
}
