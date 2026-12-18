mod create;
mod delete;
mod read;
mod update;

pub use self::create::create_profile_settings;
pub use self::delete::delete_profile_settings;
pub use self::read::{
    filter_profile_settings, get_profile_settings, list_profile_settings, ProfileSettingsFilters,
};
pub use self::update::{update_profile_settings, UpdateProfileSettings};

use crate::OperationResponse;
use rusqlite::{types::Type, Row};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AppearanceMode {
    System,
    Light,
    Dark,
}

impl AppearanceMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct ProfileSettings {
    pub user_id: String,
    pub appearance_mode: AppearanceMode,
    pub tray_suggestions_enabled: bool,
    pub launch_at_sign_in: bool,
    pub default_report_export_folder: Option<String>,
}

fn settings_from_row(row: &Row<'_>) -> rusqlite::Result<ProfileSettings> {
    let appearance_mode = match row.get::<_, String>(1)?.as_str() {
        "system" => AppearanceMode::System,
        "light" => AppearanceMode::Light,
        "dark" => AppearanceMode::Dark,
        _ => {
            return Err(rusqlite::Error::InvalidColumnType(
                1,
                "appearance_mode".to_owned(),
                Type::Text,
            ))
        }
    };

    Ok(ProfileSettings {
        user_id: row.get(0)?,
        appearance_mode,
        tray_suggestions_enabled: row.get(2)?,
        launch_at_sign_in: row.get(3)?,
        default_report_export_folder: row.get(4)?,
    })
}

fn invalid_user_id<T>(correlation_id: &str) -> OperationResponse<T> {
    OperationResponse::error(
        correlation_id,
        "INVALID_USER_ID",
        "A profile ID is required.",
    )
}

fn settings_not_found<T>(correlation_id: &str) -> OperationResponse<T> {
    OperationResponse::error(
        correlation_id,
        "PROFILE_SETTINGS_NOT_FOUND",
        "Settings were not found for this profile.",
    )
}

fn database_error<T>(
    correlation_id: &str,
    operation: &str,
    message: &str,
    error: rusqlite::Error,
) -> OperationResponse<T> {
    let diagnostic = match error.sqlite_error_code() {
        Some(code) => format!("SQLite error code: {code:?}"),
        None => "Could not execute the SQLite operation or read its result.".to_owned(),
    };

    OperationResponse::error_with_diagnostic(
        correlation_id,
        "DATABASE_ERROR",
        message,
        operation,
        diagnostic,
    )
}
