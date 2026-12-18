use super::{database_error, invalid_user_id, settings_from_row, ProfileSettings};
use crate::{DatabaseGateway, OperationResponse};
use rusqlite::{OptionalExtension, TransactionBehavior};

pub fn delete_profile_settings(
    gateway: &DatabaseGateway,
    correlation_id: &str,
    user_id: &str,
) -> OperationResponse<ProfileSettings> {
    let user_id = user_id.trim();
    if user_id.is_empty() {
        return invalid_user_id(correlation_id);
    }

    match reset_settings(gateway, user_id) {
        Ok(Some(settings)) => OperationResponse::success(
            correlation_id,
            "PROFILE_SETTINGS_RESET",
            "Appearance, tray suggestions, and launch at sign-in were reset to their defaults. \
             The report export folder was cleared.",
            settings,
        ),
        Ok(None) => {
            OperationResponse::error(correlation_id, "PROFILE_NOT_FOUND", "Profile not found.")
        }
        Err(error) => database_error(
            correlation_id,
            "delete_profile_settings",
            "Could not reset profile settings.",
            error,
        ),
    }
}

fn reset_settings(
    gateway: &DatabaseGateway,
    user_id: &str,
) -> rusqlite::Result<Option<ProfileSettings>> {
    let mut connection = gateway.open_read_write()?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;

    // The candidate row gets the schema defaults, which SQLite makes
    // available as excluded.column in the conflict branch.
    let settings = transaction
        .query_row(
            "INSERT INTO user_settings (user_id)
             SELECT user_id FROM users WHERE user_id = ?1
             ON CONFLICT (user_id) DO UPDATE SET
                 appearance_mode = excluded.appearance_mode,
                 tray_suggestions_enabled = excluded.tray_suggestions_enabled,
                 launch_at_sign_in = excluded.launch_at_sign_in,
                 default_report_export_folder = NULL
             RETURNING user_id, appearance_mode, tray_suggestions_enabled,
                       launch_at_sign_in, default_report_export_folder",
            [user_id],
            settings_from_row,
        )
        .optional()?;

    transaction.commit()?;
    Ok(settings)
}
