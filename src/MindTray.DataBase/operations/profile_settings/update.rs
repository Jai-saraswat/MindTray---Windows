use super::{
    database_error, invalid_user_id, settings_from_row, settings_not_found, AppearanceMode,
    ProfileSettings,
};
use crate::{DatabaseGateway, OperationResponse};
use rusqlite::{params, OptionalExtension, TransactionBehavior};

pub struct UpdateProfileSettings<'a> {
    pub user_id: &'a str,
    pub appearance_mode: AppearanceMode,
    pub tray_suggestions_enabled: bool,
    pub launch_at_sign_in: bool,
    // Send the current value to keep it, or None to clear it.
    pub default_report_export_folder: Option<&'a str>,
}

pub fn update_profile_settings(
    gateway: &DatabaseGateway,
    correlation_id: &str,
    request: UpdateProfileSettings<'_>,
) -> OperationResponse<ProfileSettings> {
    let user_id = request.user_id.trim();
    if user_id.is_empty() {
        return invalid_user_id(correlation_id);
    }

    match update_settings(gateway, user_id, request) {
        Ok(Some(settings)) => OperationResponse::success(
            correlation_id,
            "PROFILE_SETTINGS_UPDATED",
            "Profile settings updated.",
            settings,
        ),
        Ok(None) => settings_not_found(correlation_id),
        Err(error) => database_error(
            correlation_id,
            "update_profile_settings",
            "Could not update profile settings.",
            error,
        ),
    }
}

fn update_settings(
    gateway: &DatabaseGateway,
    user_id: &str,
    request: UpdateProfileSettings<'_>,
) -> rusqlite::Result<Option<ProfileSettings>> {
    let folder = request
        .default_report_export_folder
        .filter(|value| !value.trim().is_empty());

    let mut connection = gateway.open_read_write()?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;

    let settings = transaction
        .query_row(
            "UPDATE user_settings
             SET appearance_mode = ?2,
                 tray_suggestions_enabled = ?3,
                 launch_at_sign_in = ?4,
                 default_report_export_folder = ?5
             WHERE user_id = ?1
             RETURNING user_id, appearance_mode, tray_suggestions_enabled,
                       launch_at_sign_in, default_report_export_folder",
            params![
                user_id,
                request.appearance_mode.as_str(),
                request.tray_suggestions_enabled,
                request.launch_at_sign_in,
                folder,
            ],
            settings_from_row,
        )
        .optional()?;

    transaction.commit()?;
    Ok(settings)
}
