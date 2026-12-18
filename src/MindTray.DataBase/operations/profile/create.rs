// src/MindTray.DataBase/operations/profile/create.rs

use crate::{DatabaseGateway, OperationResponse};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::Serialize;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug)]
pub struct CreateProfile<'a> {
    // WinUI generates this once and reuses it when retrying the same create.
    pub user_id: &'a str,
    pub display_name: &'a str,
    pub email: Option<&'a str>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Profile {
    pub user_id: String,
    pub display_name: String,
    pub email: Option<String>,
    pub created_at_ms: i64,
}

#[derive(Debug)]
enum CreateProfileError {
    InvalidUserId,
    InvalidDisplayName,
    UserIdConflict,
    Clock,
    Database(rusqlite::Error),
}

impl From<rusqlite::Error> for CreateProfileError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(error)
    }
}

pub fn create_profile(
    gateway: &DatabaseGateway,
    correlation_id: &str,
    request: CreateProfile<'_>,
) -> OperationResponse<Profile> {
    match create_profile_inner(gateway, request) {
        Ok(profile) => OperationResponse::success(
            correlation_id,
            "PROFILE_CREATED",
            "Profile created.",
            profile,
        ),
        Err(CreateProfileError::InvalidUserId) => OperationResponse::error(
            correlation_id,
            "INVALID_USER_ID",
            "A valid profile UUID is required.",
        ),
        Err(CreateProfileError::InvalidDisplayName) => OperationResponse::error(
            correlation_id,
            "INVALID_DISPLAY_NAME",
            "Enter a display name.",
        ),
        Err(CreateProfileError::UserIdConflict) => OperationResponse::error(
            correlation_id,
            "IDEMPOTENCY_CONFLICT",
            "A profile with this ID already has different details.",
        ),
        Err(CreateProfileError::Clock) => OperationResponse::error(
            correlation_id,
            "CLOCK_ERROR",
            "Could not determine the profile creation time.",
        ),
        Err(CreateProfileError::Database(error)) => {
            // SQLite error details can contain data from the failed operation.
            let diagnostic = match error.sqlite_error_code() {
                Some(code) => format!("SQLite error code: {code:?}"),
                None => "Database operation failed.".to_owned(),
            };

            OperationResponse::error_with_diagnostic(
                correlation_id,
                "DATABASE_ERROR",
                "Could not create the profile.",
                "create_profile",
                diagnostic,
            )
        }
    }
}

fn create_profile_inner(
    gateway: &DatabaseGateway,
    request: CreateProfile<'_>,
) -> Result<Profile, CreateProfileError> {
    if !is_uuid(request.user_id) {
        return Err(CreateProfileError::InvalidUserId);
    }

    let display_name = request.display_name.trim();
    if display_name.is_empty() {
        return Err(CreateProfileError::InvalidDisplayName);
    }

    let email = request
        .email
        .map(str::trim)
        .filter(|value| !value.is_empty());

    let mut connection = gateway.open_read_write()?;
    // Acquire the write lock before checking whether this ID already exists.
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;

    let existing = transaction
        .query_row(
            "SELECT user_id, display_name, email, created_at_ms
             FROM users
             WHERE user_id = ?1",
            [request.user_id],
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

    if let Some(profile) = existing {
        // Retries compare against the current profile. A later edit can cause a conflict.
        if profile.display_name != display_name || profile.email.as_deref() != email {
            return Err(CreateProfileError::UserIdConflict);
        }

        transaction.commit()?;
        return Ok(profile);
    }

    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| CreateProfileError::Clock)?;
    let created_at_ms =
        i64::try_from(elapsed.as_millis()).map_err(|_| CreateProfileError::Clock)?;

    transaction.execute(
        "INSERT INTO users (user_id, display_name, email, created_at_ms)
         VALUES (?1, ?2, ?3, ?4)",
        params![request.user_id, display_name, email, created_at_ms],
    )?;

    transaction.commit()?;

    Ok(Profile {
        user_id: request.user_id.to_owned(),
        display_name: display_name.to_owned(),
        email: email.map(str::to_owned),
        created_at_ms,
    })
}

fn is_uuid(value: &str) -> bool {
    let bytes = value.as_bytes();

    bytes.len() == 36
        && bytes.iter().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                *byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}
