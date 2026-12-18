use crate::{DatabaseGateway, OperationResponse};
use rusqlite::params;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeleteOutcome {
    Deleted,
    NotFound,
    InvalidInput,
}

pub fn delete_thought(
    gateway: &DatabaseGateway,
    correlation_id: &str,
    user_id: &str,
    thought_id: &str,
) -> OperationResponse<DeleteOutcome> {
    match delete_thought_inner(gateway, user_id, thought_id) {
        Ok(DeleteOutcome::Deleted) => OperationResponse::success(
            correlation_id,
            "THOUGHT_DELETED",
            "Thought deleted.",
            DeleteOutcome::Deleted,
        ),
        Ok(DeleteOutcome::NotFound) => OperationResponse::success(
            correlation_id,
            "THOUGHT_NOT_FOUND",
            "No thought was found to delete.",
            DeleteOutcome::NotFound,
        ),
        Ok(DeleteOutcome::InvalidInput) => OperationResponse::error(
            correlation_id,
            "INVALID_INPUT",
            "A user and thought ID are required.",
        ),
        Err(error) => OperationResponse::error_with_diagnostic(
            correlation_id,
            "DATABASE_ERROR",
            "Could not delete thought.",
            "delete_thought",
            error,
        ),
    }
}

fn delete_thought_inner(
    gateway: &DatabaseGateway,
    user_id: &str,
    thought_id: &str,
) -> rusqlite::Result<DeleteOutcome> {
    if user_id.trim().is_empty() || thought_id.trim().is_empty() {
        return Ok(DeleteOutcome::InvalidInput);
    }

    let connection = gateway.open_read_write()?;

    let deleted = connection.execute(
        "DELETE FROM thoughts
         WHERE user_id = ?1 AND thought_id = ?2",
        params![user_id, thought_id],
    )?;

    Ok(if deleted == 1 {
        DeleteOutcome::Deleted
    } else {
        DeleteOutcome::NotFound
    })
}
