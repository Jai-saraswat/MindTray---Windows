// src/MindTray.DataBase/operations/profile/delete.rs

use crate::{DatabaseGateway, OperationResponse};
use serde::Serialize;

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct DeletedProfile {
    pub user_id: String,
}

pub fn delete_profile(
    gateway: &DatabaseGateway,
    correlation_id: &str,
    user_id: &str,
) -> OperationResponse<DeletedProfile> {
    let user_id = user_id.trim();

    if user_id.is_empty() {
        return OperationResponse::error(
            correlation_id,
            "INVALID_USER_ID",
            "A profile ID is required.",
        );
    }

    match delete_profile_inner(gateway, user_id) {
        Ok(true) => OperationResponse::success(
            correlation_id,
            "PROFILE_DELETED",
            "Profile deleted.",
            DeletedProfile {
                user_id: user_id.to_owned(),
            },
        ),
        Ok(false) => {
            OperationResponse::error(correlation_id, "PROFILE_NOT_FOUND", "Profile not found.")
        }
        Err(error) => {
            let diagnostic = match error.sqlite_error_code() {
                Some(code) => format!("SQLite error code: {code:?}"),
                None => "Database operation failed.".to_owned(),
            };

            OperationResponse::error_with_diagnostic(
                correlation_id,
                "DATABASE_ERROR",
                "Could not delete the profile.",
                "delete_profile",
                diagnostic,
            )
        }
    }
}

fn delete_profile_inner(gateway: &DatabaseGateway, user_id: &str) -> rusqlite::Result<bool> {
    let connection = gateway.open_read_write()?;

    // The WinUI handler owns confirmation. SQLite applies the schema's
    // ON DELETE CASCADE rules atomically with this statement.
    // Attachment files on disk require separate filesystem cleanup.
    let deleted = connection.execute("DELETE FROM users WHERE user_id = ?1", [user_id])?;

    Ok(deleted != 0)
}
