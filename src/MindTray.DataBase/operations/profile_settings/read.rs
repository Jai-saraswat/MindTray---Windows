use super::{
    database_error, invalid_user_id, settings_from_row, settings_not_found, AppearanceMode,
    ProfileSettings,
};
use crate::{DatabaseGateway, OperationResponse};
use rusqlite::{params, OptionalExtension};

#[derive(Debug, Default)]
pub struct ProfileSettingsFilters {
    pub appearance_mode: Option<AppearanceMode>,
    pub tray_suggestions_enabled: Option<bool>,
    pub launch_at_sign_in: Option<bool>,
    pub has_default_report_export_folder: Option<bool>,
}

pub fn get_profile_settings(
    gateway: &DatabaseGateway,
    correlation_id: &str,
    user_id: &str,
) -> OperationResponse<ProfileSettings> {
    let user_id = user_id.trim();
    if user_id.is_empty() {
        return invalid_user_id(correlation_id);
    }

    let result = (|| -> rusqlite::Result<Option<ProfileSettings>> {
        let connection = gateway.open_read_only()?;
        connection
            .query_row(
                "SELECT user_id, appearance_mode, tray_suggestions_enabled,
                        launch_at_sign_in, default_report_export_folder
                 FROM user_settings
                 WHERE user_id = ?1",
                [user_id],
                settings_from_row,
            )
            .optional()
    })();

    match result {
        Ok(Some(settings)) => OperationResponse::success(
            correlation_id,
            "PROFILE_SETTINGS_FOUND",
            "Profile settings loaded.",
            settings,
        ),
        Ok(None) => settings_not_found(correlation_id),
        Err(error) => database_error(
            correlation_id,
            "get_profile_settings",
            "Could not read profile settings.",
            error,
        ),
    }
}

pub fn list_profile_settings(
    gateway: &DatabaseGateway,
    correlation_id: &str,
) -> OperationResponse<Vec<ProfileSettings>> {
    match query_settings(gateway, ProfileSettingsFilters::default()) {
        Ok(settings) => OperationResponse::success(
            correlation_id,
            "PROFILE_SETTINGS_LISTED",
            "Profile settings loaded.",
            settings,
        ),
        Err(error) => database_error(
            correlation_id,
            "list_profile_settings",
            "Could not list profile settings.",
            error,
        ),
    }
}

pub fn filter_profile_settings(
    gateway: &DatabaseGateway,
    correlation_id: &str,
    filters: ProfileSettingsFilters,
) -> OperationResponse<Vec<ProfileSettings>> {
    match query_settings(gateway, filters) {
        Ok(settings) => OperationResponse::success(
            correlation_id,
            "PROFILE_SETTINGS_FILTERED",
            "Profile settings search completed.",
            settings,
        ),
        Err(error) => database_error(
            correlation_id,
            "filter_profile_settings",
            "Could not filter profile settings.",
            error,
        ),
    }
}

fn query_settings(
    gateway: &DatabaseGateway,
    filters: ProfileSettingsFilters,
) -> rusqlite::Result<Vec<ProfileSettings>> {
    let connection = gateway.open_read_only()?;
    let mut statement = connection.prepare(
        "SELECT user_id, appearance_mode, tray_suggestions_enabled,
                launch_at_sign_in, default_report_export_folder
         FROM user_settings
         WHERE (?1 IS NULL OR appearance_mode = ?1)
           AND (?2 IS NULL OR tray_suggestions_enabled = ?2)
           AND (?3 IS NULL OR launch_at_sign_in = ?3)
           AND (?4 IS NULL OR (default_report_export_folder IS NOT NULL) = ?4)
         ORDER BY user_id",
    )?;

    let rows = statement.query_map(
        params![
            filters.appearance_mode.map(AppearanceMode::as_str),
            filters.tray_suggestions_enabled,
            filters.launch_at_sign_in,
            filters.has_default_report_export_folder,
        ],
        settings_from_row,
    )?;

    rows.collect()
}
