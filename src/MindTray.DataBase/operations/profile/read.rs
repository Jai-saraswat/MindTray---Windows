// src/MindTray.DataBase/operations/profile/read.rs
use super::create::Profile;
use crate::{DatabaseGateway, OperationResponse};
use rusqlite::{params, OptionalExtension, Row};

#[derive(Debug, Default)]
pub struct ProfileFilters<'a> {
    // SQLite's built-in lower() folds ASCII characters.
    pub display_name_contains: Option<&'a str>,
    pub email_contains: Option<&'a str>,
    // Some(true) selects profiles with email, Some(false) selects profiles without it.
    pub has_email: Option<bool>,
}

pub fn get_profile(
    gateway: &DatabaseGateway,
    correlation_id: &str,
    user_id: &str,
) -> OperationResponse<Profile> {
    let user_id = user_id.trim();

    if user_id.is_empty() {
        return OperationResponse::error(
            correlation_id,
            "INVALID_USER_ID",
            "A profile ID is required.",
        );
    }

    let result = (|| -> rusqlite::Result<Option<Profile>> {
        let connection = gateway.open_read_only()?;

        connection
            .query_row(
                "SELECT user_id, display_name, email, created_at_ms
                 FROM users
                 WHERE user_id = ?1",
                [user_id],
                profile_from_row,
            )
            .optional()
    })();

    match result {
        Ok(Some(profile)) => {
            OperationResponse::success(correlation_id, "PROFILE_FOUND", "Profile found.", profile)
        }
        Ok(None) => {
            OperationResponse::error(correlation_id, "PROFILE_NOT_FOUND", "Profile not found.")
        }
        Err(error) => database_error(correlation_id, "get_profile", error),
    }
}

pub fn list_profiles(
    gateway: &DatabaseGateway,
    correlation_id: &str,
) -> OperationResponse<Vec<Profile>> {
    match query_profiles(gateway, ProfileFilters::default()) {
        Ok(profiles) => OperationResponse::success(
            correlation_id,
            "PROFILES_LISTED",
            "Profiles loaded.",
            profiles,
        ),
        Err(error) => database_error(correlation_id, "list_profiles", error),
    }
}

pub fn filter_profiles(
    gateway: &DatabaseGateway,
    correlation_id: &str,
    filters: ProfileFilters<'_>,
) -> OperationResponse<Vec<Profile>> {
    match query_profiles(gateway, filters) {
        Ok(profiles) => OperationResponse::success(
            correlation_id,
            "PROFILES_FILTERED",
            "Profile search completed.",
            profiles,
        ),
        Err(error) => database_error(correlation_id, "filter_profiles", error),
    }
}

fn query_profiles(
    gateway: &DatabaseGateway,
    filters: ProfileFilters<'_>,
) -> rusqlite::Result<Vec<Profile>> {
    let display_name = filters
        .display_name_contains
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let email = filters
        .email_contains
        .map(str::trim)
        .filter(|value| !value.is_empty());

    let connection = gateway.open_read_only()?;
    let mut statement = connection.prepare(
        "SELECT user_id, display_name, email, created_at_ms
         FROM users
         WHERE (?1 IS NULL OR instr(lower(display_name), lower(?1)) > 0)
           AND (?2 IS NULL OR instr(lower(email), lower(?2)) > 0)
           AND (?3 IS NULL OR (email IS NOT NULL) = ?3)
         ORDER BY created_at_ms DESC, user_id ASC",
    )?;

    // All supplied filters must match. An empty result is a successful read.
    let rows = statement.query_map(
        params![display_name, email, filters.has_email],
        profile_from_row,
    )?;

    rows.collect()
}

fn profile_from_row(row: &Row<'_>) -> rusqlite::Result<Profile> {
    Ok(Profile {
        user_id: row.get(0)?,
        display_name: row.get(1)?,
        email: row.get(2)?,
        created_at_ms: row.get(3)?,
    })
}

fn database_error<T>(
    correlation_id: &str,
    operation: &str,
    error: rusqlite::Error,
) -> OperationResponse<T> {
    let diagnostic = match error.sqlite_error_code() {
        Some(code) => format!("SQLite error code: {code:?}"),
        None => "Database operation failed.".to_owned(),
    };

    OperationResponse::error_with_diagnostic(
        correlation_id,
        "DATABASE_ERROR",
        "Could not read profile data.",
        operation,
        diagnostic,
    )
}
