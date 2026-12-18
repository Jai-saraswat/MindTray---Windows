use super::{database_error, invalid_user_id, settings_from_row, ProfileSettings};
use crate::{DatabaseGateway, OperationResponse};
use rusqlite::{OptionalExtension, TransactionBehavior};

pub fn create_profile_settings(
    gateway: &DatabaseGateway,
    correlation_id: &str,
    user_id: &str,
) -> OperationResponse<ProfileSettings> {
    let user_id = user_id.trim();
    if user_id.is_empty() {
        return invalid_user_id(correlation_id);
    }

    match create_settings(gateway, user_id) {
        Ok(Some(settings)) => OperationResponse::success(
            correlation_id,
            "PROFILE_SETTINGS_READY",
            "Profile settings are ready.",
            settings,
        ),
        Ok(None) => {
            OperationResponse::error(correlation_id, "PROFILE_NOT_FOUND", "Profile not found.")
        }
        Err(error) => database_error(
            correlation_id,
            "create_profile_settings",
            "Could not initialize profile settings.",
            error,
        ),
    }
}

fn create_settings(
    gateway: &DatabaseGateway,
    user_id: &str,
) -> rusqlite::Result<Option<ProfileSettings>> {
    let mut connection = gateway.open_read_write()?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;

    transaction.execute(
        "INSERT INTO user_settings (user_id)
         SELECT user_id FROM users WHERE user_id = ?1
         ON CONFLICT (user_id) DO NOTHING",
        [user_id],
    )?;

    let settings = transaction
        .query_row(
            "SELECT user_id, appearance_mode, tray_suggestions_enabled,
                    launch_at_sign_in, default_report_export_folder
             FROM user_settings
             WHERE user_id = ?1",
            [user_id],
            settings_from_row,
        )
        .optional()?;

    transaction.commit()?;
    Ok(settings)
}
