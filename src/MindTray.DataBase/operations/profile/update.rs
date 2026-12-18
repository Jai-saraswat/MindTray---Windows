// src/MindTray.DataBase/operations/profile/update.rs
use super::create::Profile;
use crate::{DatabaseGateway, OperationResponse};
use rusqlite::{params, OptionalExtension, TransactionBehavior};

pub struct UpdateProfile<'a> {
    pub user_id: &'a str,
    pub display_name: &'a str,
    // Send the current email to keep it, or None to clear it.
    pub email: Option<&'a str>,
}

pub fn update_profile(
    gateway: &DatabaseGateway,
    correlation_id: &str,
    request: UpdateProfile<'_>,
) -> OperationResponse<Profile> {
    let user_id = request.user_id.trim();
    let display_name = request.display_name.trim();
    let email = request
        .email
        .map(str::trim)
        .filter(|value| !value.is_empty());

    if user_id.is_empty() {
        return OperationResponse::error(
            correlation_id,
            "INVALID_USER_ID",
            "A profile ID is required.",
        );
    }

    if display_name.is_empty() {
        return OperationResponse::error(
            correlation_id,
            "INVALID_DISPLAY_NAME",
            "Enter a display name.",
        );
    }

    match update_profile_inner(gateway, user_id, display_name, email) {
        Ok(Some(profile)) => OperationResponse::success(
            correlation_id,
            "PROFILE_UPDATED",
            "Profile updated.",
            profile,
        ),
        Ok(None) => {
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
                "Could not update the profile.",
                "update_profile",
                diagnostic,
            )
        }
    }
}

fn update_profile_inner(
    gateway: &DatabaseGateway,
    user_id: &str,
    display_name: &str,
    email: Option<&str>,
) -> rusqlite::Result<Option<Profile>> {
    let mut connection = gateway.open_read_write()?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;

    let profile = transaction
        .query_row(
            "UPDATE users
             SET display_name = ?2, email = ?3
             WHERE user_id = ?1
             RETURNING user_id, display_name, email, created_at_ms",
            params![user_id, display_name, email],
            |row| {
                Ok(Profile {
                    user_id: row.get(0)?,
                    display_name: row.get(1)?,
                    email: row.get(2)?,
                    created_at_ms: row.get(3)?,
                })
            },
        )
        .optional()?;

    transaction.commit()?;
    Ok(profile)
}
