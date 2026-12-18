use mindtray_database::{
    profiles::{
        create_profile, delete_profile, filter_profiles, get_profile, list_profiles,
        update_profile, CreateProfile, ProfileFilters, UpdateProfile,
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
    let json: serde_json::Value =
        serde_json::from_str(&response.to_json().expect("serialize operation response"))
            .expect("parse operation response JSON");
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
            "mindtray-profile-crud-test-{}-{timestamp}",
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
    }
}

impl Drop for TestDatabase {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

#[test]
fn profile_crud_operations_complete_a_full_workflow() {
    println!("[1/7] Create a disposable database and apply the MindTray schema");
    let database = TestDatabase::new();
    database.initialize();
    let gateway = DatabaseGateway::new(&database.path);

    println!("[2/7] Create a profile and verify an identical retry is idempotent");
    let user_id = "f4a8dbe4-2668-4fd6-8c61-f7bdf2efa935";
    let correlation_id = "5fdd1af7-e755-4c66-a609-4595bd987355";
    let created = create_profile(
        &gateway,
        correlation_id,
        CreateProfile {
            user_id,
            display_name: "Jai",
            email: Some("jai@example.com"),
        },
    );
    assert_contract(
        &created,
        correlation_id,
        OperationStatus::Success,
        "PROFILE_CREATED",
    );
    let original_profile = created.result.as_ref().expect("created profile");
    assert_eq!(original_profile.user_id, user_id);
    assert_eq!(original_profile.display_name, "Jai");
    assert_eq!(original_profile.email.as_deref(), Some("jai@example.com"));

    let correlation_id = "17c71436-6cf4-42d2-b9b4-e201cdd64b36";
    let retried = create_profile(
        &gateway,
        correlation_id,
        CreateProfile {
            user_id,
            display_name: "Jai",
            email: Some("jai@example.com"),
        },
    );
    assert_contract(
        &retried,
        correlation_id,
        OperationStatus::Success,
        "PROFILE_CREATED",
    );
    assert_eq!(retried.result.as_ref(), Some(original_profile));

    println!("[3/7] Reject invalid profile data with the standard error response");
    let correlation_id = "c057ecdc-b598-47df-8ce6-2a7ccb81209b";
    let invalid = create_profile(
        &gateway,
        correlation_id,
        CreateProfile {
            user_id: "a7fd7eae-6e8f-43d9-a38e-d58f38ffbc82",
            display_name: "   ",
            email: None,
        },
    );
    assert_contract(
        &invalid,
        correlation_id,
        OperationStatus::Error,
        "INVALID_DISPLAY_NAME",
    );

    println!("[4/7] Read, list, and filter profiles");
    let correlation_id = "029e1c49-80b6-4b79-9a7a-f2dbdd19a018";
    let read = get_profile(&gateway, correlation_id, user_id);
    assert_contract(
        &read,
        correlation_id,
        OperationStatus::Success,
        "PROFILE_FOUND",
    );
    assert_eq!(read.result.as_ref(), Some(original_profile));

    let correlation_id = "a41eaa20-4e8d-4c62-9aa4-8585fa1d04fd";
    let listed = list_profiles(&gateway, correlation_id);
    assert_contract(
        &listed,
        correlation_id,
        OperationStatus::Success,
        "PROFILES_LISTED",
    );
    assert_eq!(listed.result.as_ref().expect("profile list").len(), 1);

    let correlation_id = "77e34c2d-023d-472a-bf01-64cc4f0e2868";
    let filtered = filter_profiles(
        &gateway,
        correlation_id,
        ProfileFilters {
            display_name_contains: Some("jai"),
            email_contains: Some("example.com"),
            has_email: Some(true),
        },
    );
    assert_contract(
        &filtered,
        correlation_id,
        OperationStatus::Success,
        "PROFILES_FILTERED",
    );
    assert_eq!(
        filtered.result.as_ref().expect("filtered profiles").len(),
        1
    );

    println!("[5/7] Update profile details and clear the email");
    let correlation_id = "88e34c2d-023d-472a-bf01-64cc4f0e2868";
    let updated = update_profile(
        &gateway,
        correlation_id,
        UpdateProfile {
            user_id,
            display_name: "Jai Saraswat",
            email: None,
        },
    );
    assert_contract(
        &updated,
        correlation_id,
        OperationStatus::Success,
        "PROFILE_UPDATED",
    );
    let updated_profile = updated.result.as_ref().expect("updated profile");
    assert_eq!(updated_profile.display_name, "Jai Saraswat");
    assert_eq!(updated_profile.email, None);
    assert_eq!(
        updated_profile.created_at_ms,
        original_profile.created_at_ms
    );

    println!("[6/7] Delete the profile and verify related settings cascade");
    {
        let connection = gateway
            .open_read_write()
            .expect("open database to seed related settings");
        connection
            .execute("INSERT INTO user_settings (user_id) VALUES (?1)", [user_id])
            .expect("insert related settings");
    }

    let correlation_id = "98e34c2d-023d-472a-bf01-64cc4f0e2868";
    let deleted = delete_profile(&gateway, correlation_id, user_id);
    assert_contract(
        &deleted,
        correlation_id,
        OperationStatus::Success,
        "PROFILE_DELETED",
    );
    assert_eq!(
        deleted
            .result
            .as_ref()
            .map(|profile| profile.user_id.as_str()),
        Some(user_id)
    );

    let connection = gateway
        .open_read_only()
        .expect("open database to verify profile deletion");
    let settings_count: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM user_settings WHERE user_id = ?1",
            [user_id],
            |row| row.get(0),
        )
        .expect("count related settings");
    assert_eq!(settings_count, 0);
    drop(connection);

    let correlation_id = "f8e34c2d-023d-472a-bf01-64cc4f0e2868";
    let missing = get_profile(&gateway, correlation_id, user_id);
    assert_contract(
        &missing,
        correlation_id,
        OperationStatus::Error,
        "PROFILE_NOT_FOUND",
    );

    println!("[7/7] Confirm deleting the missing profile returns a stable error");
    let correlation_id = "a8e34c2d-023d-472a-bf01-64cc4f0e2868";
    let missing_delete = delete_profile(&gateway, correlation_id, user_id);
    assert_contract(
        &missing_delete,
        correlation_id,
        OperationStatus::Error,
        "PROFILE_NOT_FOUND",
    );

    println!("Profile CRUD workflow completed successfully.");
}
