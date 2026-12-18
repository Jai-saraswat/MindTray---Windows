use mindtray_database::{
    thoughts::{
        create_thought, delete_thought, filter_thoughts, get_thought, list_thoughts,
        update_thought, CaptureFilter, CaptureMethod, CreateOutcome, CreateThought, DeleteOutcome,
        InboxStatus, NewAttachment, ThoughtFilters, ThoughtPage, UpdateOutcome, UpdateThought,
    },
    DatabaseGateway, OperationResponse, OperationStatus,
};
use rusqlite::Connection;
use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn assert_contract<T: Serialize>(
    response: &OperationResponse<T>,
    correlation_id: &str,
    expected_status: OperationStatus,
    expected_code: &str,
) {
    let serialized = response.to_json().expect("serialize operation response");
    let json: serde_json::Value =
        serde_json::from_str(&serialized).expect("parse operation response JSON");
    let fields = json
        .as_object()
        .expect("operation response should serialize as an object");

    assert_eq!(fields.len(), 5);
    for field in [
        "status",
        "code",
        "status_message",
        "result",
        "correlation_id",
    ] {
        assert!(fields.contains_key(field), "response is missing {field}");
    }

    assert_eq!(response.status, expected_status);
    assert_eq!(
        json["status"],
        match expected_status {
            OperationStatus::Success => "success",
            OperationStatus::Error => "error",
        }
    );
    assert_eq!(json["code"], expected_code);
    assert!(json["status_message"].is_string());
    assert_eq!(json["correlation_id"], correlation_id);

    if expected_status == OperationStatus::Error {
        assert!(json["result"].is_null());
    }
}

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
            "mindtray-thought-crud-test-{}-{timestamp}",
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
                ("crud-test-user", "Thought CRUD test", 1_i64),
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
fn thought_crud_operations_complete_an_image_capture_workflow() {
    println!("[1/6] Create a disposable database and apply the MindTray schema");
    let database = TestDatabase::new();
    database.initialize();
    let gateway = DatabaseGateway::new(&database.path);

    println!("[2/6] Create an image-backed snip thought");
    let thought_id = "123e4567-e89b-12d3-a456-426614174010";
    let attachment = NewAttachment {
        attachment_id: "123e4567-e89b-12d3-a456-426614174011".to_owned(),
        file_storage_key: "captures/sample-snip.png".to_owned(),
        media_type: "image/png".to_owned(),
        file_size_bytes: 4096,
        file_sha256: "a".repeat(64),
    };
    let attachments = [attachment];

    let invalid_correlation_id = "d055e8ab-9486-4824-973b-1e4cc2323b1a";
    let invalid_response = create_thought(
        &gateway,
        invalid_correlation_id,
        CreateThought {
            thought_id: "not-a-uuid",
            user_id: "crud-test-user",
            title: Some("Invalid thought"),
            thought_text: "This request should fail.",
            capture_method: CaptureMethod::Snip,
            attachments: &attachments,
        },
    );
    assert_contract(
        &invalid_response,
        invalid_correlation_id,
        OperationStatus::Error,
        "INVALID_INPUT",
    );

    let create_request = CreateThought {
        thought_id,
        user_id: "crud-test-user",
        title: Some("A useful screen detail"),
        thought_text: "Look into this chart later.",
        capture_method: CaptureMethod::Snip,
        attachments: &attachments,
    };
    let correlation_id = "5fdd1af7-e755-4c66-a609-4595bd987355";
    let response = create_thought(&gateway, correlation_id, create_request);
    assert_contract(
        &response,
        correlation_id,
        OperationStatus::Success,
        "THOUGHT_CREATED",
    );
    assert_eq!(response.result, Some(CreateOutcome::Created));

    println!("[3/6] Read the thought and filter it by capture type and text");
    let correlation_id = "17c71436-6cf4-42d2-b9b4-e201cdd64b36";
    let response = get_thought(&gateway, correlation_id, "crud-test-user", thought_id);
    assert_contract(
        &response,
        correlation_id,
        OperationStatus::Success,
        "THOUGHT_FOUND",
    );
    let detail = response.result.expect("created thought should exist");
    assert_eq!(detail.thought.capture_method, "snip");
    assert_eq!(detail.thought.attachment_count, 1);
    assert_eq!(detail.attachments.len(), 1);
    assert_eq!(
        detail.attachments[0].file_storage_key,
        "captures/sample-snip.png"
    );

    let correlation_id = "c057ecdc-b598-47df-8ce6-2a7ccb81209b";
    let response = filter_thoughts(
        &gateway,
        correlation_id,
        "crud-test-user",
        ThoughtFilters {
            inbox_status: Some(InboxStatus::Inbox),
            capture_method: Some(CaptureFilter::Snip),
            search_text: Some("chart"),
        },
        ThoughtPage::default(),
    );
    assert_contract(
        &response,
        correlation_id,
        OperationStatus::Success,
        "THOUGHTS_FILTERED",
    );
    let filtered = response.result.expect("filtered thoughts");
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].thought_id, thought_id);

    let correlation_id = "a41eaa20-4e8d-4c62-9aa4-8585fa1d04fd";
    let response = list_thoughts(
        &gateway,
        correlation_id,
        "crud-test-user",
        ThoughtPage::default(),
    );
    assert_contract(
        &response,
        correlation_id,
        OperationStatus::Success,
        "THOUGHTS_LISTED",
    );
    assert_eq!(response.result.as_ref().unwrap().len(), 1);

    println!("[4/6] Update the thought and verify its revision");
    let correlation_id = "029e1c49-80b6-4b79-9a7a-f2dbdd19a018";
    let response = update_thought(
        &gateway,
        correlation_id,
        UpdateThought {
            user_id: "crud-test-user",
            thought_id,
            expected_revision: 1,
            title: Some("Chart detail to research"),
            thought_text: "Compare this chart with the latest data.",
        },
    );
    assert_contract(
        &response,
        correlation_id,
        OperationStatus::Success,
        "THOUGHT_UPDATED",
    );
    assert_eq!(
        response.result,
        Some(UpdateOutcome::Updated {
            content_revision: 2
        })
    );

    let stale_correlation_id = "a8e34c2d-023d-472a-bf01-64cc4f0e2868";
    let stale_response = update_thought(
        &gateway,
        stale_correlation_id,
        UpdateThought {
            user_id: "crud-test-user",
            thought_id,
            expected_revision: 1,
            title: Some("Stale edit"),
            thought_text: "This update should be rejected.",
        },
    );
    assert_contract(
        &stale_response,
        stale_correlation_id,
        OperationStatus::Error,
        "THOUGHT_REVISION_CONFLICT",
    );

    let correlation_id = "77e34c2d-023d-472a-bf01-64cc4f0e2868";
    let response = get_thought(&gateway, correlation_id, "crud-test-user", thought_id);
    assert_contract(
        &response,
        correlation_id,
        OperationStatus::Success,
        "THOUGHT_FOUND",
    );
    let updated = response.result.expect("updated thought should exist");
    assert_eq!(
        updated.thought.title.as_deref(),
        Some("Chart detail to research")
    );
    assert_eq!(updated.thought.content_revision, 2);
    assert_eq!(updated.thought.attachment_count, 1);

    println!("[5/6] Delete the thought and verify its attachment cascades");
    let correlation_id = "88e34c2d-023d-472a-bf01-64cc4f0e2868";
    let response = delete_thought(&gateway, correlation_id, "crud-test-user", thought_id);
    assert_contract(
        &response,
        correlation_id,
        OperationStatus::Success,
        "THOUGHT_DELETED",
    );
    assert_eq!(response.result, Some(DeleteOutcome::Deleted));

    let correlation_id = "f8e34c2d-023d-472a-bf01-64cc4f0e2868";
    let response = get_thought(&gateway, correlation_id, "crud-test-user", thought_id);
    assert_contract(
        &response,
        correlation_id,
        OperationStatus::Success,
        "THOUGHT_NOT_FOUND",
    );
    assert!(response.result.is_none());
    {
        let connection = gateway
            .open_read_only()
            .expect("open database read-only to verify cascade");
        let attachment_count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM thought_attachments WHERE thought_id = ?1",
                [thought_id],
                |row| row.get(0),
            )
            .expect("count remaining attachments");
        assert_eq!(attachment_count, 0);
    }

    println!("[6/6] Verify deleting the same thought again is a no-op");
    let correlation_id = "98e34c2d-023d-472a-bf01-64cc4f0e2868";
    let response = delete_thought(&gateway, correlation_id, "crud-test-user", thought_id);
    assert_contract(
        &response,
        correlation_id,
        OperationStatus::Success,
        "THOUGHT_NOT_FOUND",
    );
    assert_eq!(response.result, Some(DeleteOutcome::NotFound));

    println!("Thought CRUD workflow completed successfully.");
}
