use mindtray_database::{
    profile_settings::{
        create_profile_settings, delete_profile_settings, filter_profile_settings,
        get_profile_settings, list_profile_settings, update_profile_settings, AppearanceMode,
        ProfileSettingsFilters, UpdateProfileSettings,
    },
    profiles::{create_profile, CreateProfile},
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
            "mindtray-profile-settings-test-{}-{timestamp}",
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
fn profile_settings_crud_operations_complete_a_full_workflow() {
    println!("[1/8] Create a disposable database and apply the MindTray schema");
    let database = TestDatabase::new();
    database.initialize();
    let gateway = DatabaseGateway::new(&database.path);

    println!("[2/8] Create a profile for the settings foreign key");
    let user_id = "f4a8dbe4-2668-4fd6-8c61-f7bdf2efa935";
    let correlation_id = "5fdd1af7-e755-4c66-a609-4595bd987355";
    let profile = create_profile(
        &gateway,
        correlation_id,
        CreateProfile {
            user_id,
            display_name: "Settings test",
            email: None,
        },
    );
    assert_contract(
        &profile,
        correlation_id,
        OperationStatus::Success,
        "PROFILE_CREATED",
    );

    println!("[3/8] Create default settings and verify create is idempotent");
    let correlation_id = "17c71436-6cf4-42d2-b9b4-e201cdd64b36";
    let created = create_profile_settings(&gateway, correlation_id, user_id);
    assert_contract(
        &created,
        correlation_id,
        OperationStatus::Success,
        "PROFILE_SETTINGS_READY",
    );
    let defaults = created.result.as_ref().expect("default profile settings");
    assert_eq!(defaults.user_id, user_id);
    assert_eq!(defaults.appearance_mode, AppearanceMode::System);
    assert!(defaults.tray_suggestions_enabled);
    assert!(!defaults.launch_at_sign_in);
    assert_eq!(defaults.default_report_export_folder, None);

    let correlation_id = "c057ecdc-b598-47df-8ce6-2a7ccb81209b";
    let retried = create_profile_settings(&gateway, correlation_id, user_id);
    assert_contract(
        &retried,
        correlation_id,
        OperationStatus::Success,
        "PROFILE_SETTINGS_READY",
    );
    assert_eq!(retried.result.as_ref(), Some(defaults));

    println!("[4/8] Read, list, and filter default settings");
    let correlation_id = "029e1c49-80b6-4b79-9a7a-f2dbdd19a018";
    let read = get_profile_settings(&gateway, correlation_id, user_id);
    assert_contract(
        &read,
        correlation_id,
        OperationStatus::Success,
        "PROFILE_SETTINGS_FOUND",
    );
    assert_eq!(read.result.as_ref(), Some(defaults));

    let correlation_id = "a41eaa20-4e8d-4c62-9aa4-8585fa1d04fd";
    let listed = list_profile_settings(&gateway, correlation_id);
    assert_contract(
        &listed,
        correlation_id,
        OperationStatus::Success,
        "PROFILE_SETTINGS_LISTED",
    );
    assert_eq!(listed.result.as_ref().expect("settings list").len(), 1);

    let correlation_id = "77e34c2d-023d-472a-bf01-64cc4f0e2868";
    let filtered = filter_profile_settings(
        &gateway,
        correlation_id,
        ProfileSettingsFilters {
            appearance_mode: Some(AppearanceMode::System),
            tray_suggestions_enabled: Some(true),
            launch_at_sign_in: Some(false),
            has_default_report_export_folder: Some(false),
        },
    );
    assert_contract(
        &filtered,
        correlation_id,
        OperationStatus::Success,
        "PROFILE_SETTINGS_FILTERED",
    );
    assert_eq!(
        filtered.result.as_ref().expect("filtered settings").len(),
        1
    );

    println!("[5/8] Update appearance, tray, launch, and export-folder settings");
    let correlation_id = "88e34c2d-023d-472a-bf01-64cc4f0e2868";
    let updated = update_profile_settings(
        &gateway,
        correlation_id,
        UpdateProfileSettings {
            user_id,
            appearance_mode: AppearanceMode::Dark,
            tray_suggestions_enabled: false,
            launch_at_sign_in: true,
            default_report_export_folder: Some("C:\\MindTray\\Reports"),
        },
    );
    assert_contract(
        &updated,
        correlation_id,
        OperationStatus::Success,
        "PROFILE_SETTINGS_UPDATED",
    );
    let updated_settings = updated.result.as_ref().expect("updated settings");
    assert_eq!(updated_settings.appearance_mode, AppearanceMode::Dark);
    assert!(!updated_settings.tray_suggestions_enabled);
    assert!(updated_settings.launch_at_sign_in);
    assert_eq!(
        updated_settings.default_report_export_folder.as_deref(),
        Some("C:\\MindTray\\Reports")
    );

    let correlation_id = "98e34c2d-023d-472a-bf01-64cc4f0e2868";
    let filtered = filter_profile_settings(
        &gateway,
        correlation_id,
        ProfileSettingsFilters {
            appearance_mode: Some(AppearanceMode::Dark),
            tray_suggestions_enabled: Some(false),
            launch_at_sign_in: Some(true),
            has_default_report_export_folder: Some(true),
        },
    );
    assert_contract(
        &filtered,
        correlation_id,
        OperationStatus::Success,
        "PROFILE_SETTINGS_FILTERED",
    );
    assert_eq!(
        filtered
            .result
            .as_ref()
            .expect("updated settings filter")
            .len(),
        1
    );

    println!("[6/8] Reset settings and verify schema defaults are restored");
    let correlation_id = "f8e34c2d-023d-472a-bf01-64cc4f0e2868";
    let reset = delete_profile_settings(&gateway, correlation_id, user_id);
    assert_contract(
        &reset,
        correlation_id,
        OperationStatus::Success,
        "PROFILE_SETTINGS_RESET",
    );
    let reset_settings = reset.result.as_ref().expect("reset settings");
    assert_eq!(reset_settings.appearance_mode, AppearanceMode::System);
    assert!(reset_settings.tray_suggestions_enabled);
    assert!(!reset_settings.launch_at_sign_in);
    assert_eq!(reset_settings.default_report_export_folder, None);

    println!("[7/8] Confirm reset settings persist when read again");
    let correlation_id = "a8e34c2d-023d-472a-bf01-64cc4f0e2868";
    let read = get_profile_settings(&gateway, correlation_id, user_id);
    assert_contract(
        &read,
        correlation_id,
        OperationStatus::Success,
        "PROFILE_SETTINGS_FOUND",
    );
    assert_eq!(read.result.as_ref(), Some(reset_settings));

    println!("[8/8] Verify missing-profile and invalid-ID responses");
    let missing_user_id = "a7fd7eae-6e8f-43d9-a38e-d58f38ffbc82";
    let correlation_id = "b8e34c2d-023d-472a-bf01-64cc4f0e2868";
    let missing = create_profile_settings(&gateway, correlation_id, missing_user_id);
    assert_contract(
        &missing,
        correlation_id,
        OperationStatus::Error,
        "PROFILE_NOT_FOUND",
    );

    let correlation_id = "d055e8ab-9486-4824-973b-1e4cc2323b1a";
    let invalid = get_profile_settings(&gateway, correlation_id, "  ");
    assert_contract(
        &invalid,
        correlation_id,
        OperationStatus::Error,
        "INVALID_USER_ID",
    );

    println!("Profile settings CRUD workflow completed successfully.");
}
