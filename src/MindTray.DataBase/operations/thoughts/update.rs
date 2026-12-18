use crate::{DatabaseGateway, OperationResponse};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::Serialize;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct UpdateThought<'a> {
    pub user_id: &'a str,
    pub thought_id: &'a str,
    pub expected_revision: i64,
    pub title: Option<&'a str>,
    pub thought_text: &'a str,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum UpdateOutcome {
    Updated { content_revision: i64 },
    Unchanged { content_revision: i64 },
    NotFound,
    ConversationStarted,
    RevisionConflict { current_revision: i64 },
}

#[derive(Debug)]
pub enum UpdateThoughtError {
    InvalidInput(&'static str),
    Clock,
    Database(rusqlite::Error),
}

impl std::fmt::Display for UpdateThoughtError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidInput(message) => formatter.write_str(message),
            Self::Clock => formatter.write_str("Could not determine the update time."),
            Self::Database(error) => write!(formatter, "Could not update thought: {error}"),
        }
    }
}

impl std::error::Error for UpdateThoughtError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Database(error) => Some(error),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for UpdateThoughtError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(error)
    }
}

pub fn update_thought(
    gateway: &DatabaseGateway,
    correlation_id: &str,
    request: UpdateThought<'_>,
) -> OperationResponse<UpdateOutcome> {
    match update_thought_inner(gateway, request) {
        Ok(UpdateOutcome::Updated { content_revision }) => OperationResponse::success(
            correlation_id,
            "THOUGHT_UPDATED",
            "Thought updated.",
            UpdateOutcome::Updated { content_revision },
        ),
        Ok(UpdateOutcome::Unchanged { content_revision }) => OperationResponse::success(
            correlation_id,
            "THOUGHT_UNCHANGED",
            "Thought is already up to date.",
            UpdateOutcome::Unchanged { content_revision },
        ),
        Ok(UpdateOutcome::NotFound) => {
            OperationResponse::error(correlation_id, "THOUGHT_NOT_FOUND", "Thought not found.")
        }
        Ok(UpdateOutcome::ConversationStarted) => OperationResponse::error(
            correlation_id,
            "THOUGHT_LOCKED_BY_CONVERSATION",
            "Thought cannot be edited after reflection has started.",
        ),
        Ok(UpdateOutcome::RevisionConflict { .. }) => OperationResponse::error(
            correlation_id,
            "THOUGHT_REVISION_CONFLICT",
            "Thought changed. Reload it before editing.",
        ),
        Err(UpdateThoughtError::InvalidInput(message)) => {
            OperationResponse::error(correlation_id, "INVALID_INPUT", message)
        }
        Err(UpdateThoughtError::Clock) => OperationResponse::error(
            correlation_id,
            "CLOCK_ERROR",
            "Could not determine the update time.",
        ),
        Err(UpdateThoughtError::Database(error)) => OperationResponse::error_with_diagnostic(
            correlation_id,
            "DATABASE_ERROR",
            "Could not update thought.",
            "update_thought",
            error,
        ),
    }
}

fn update_thought_inner(
    gateway: &DatabaseGateway,
    request: UpdateThought<'_>,
) -> Result<UpdateOutcome, UpdateThoughtError> {
    if request.user_id.trim().is_empty()
        || request.thought_id.trim().is_empty()
        || request.expected_revision < 1
    {
        return Err(UpdateThoughtError::InvalidInput(
            "A user ID, thought ID, and positive content revision are required.",
        ));
    }

    let title = request
        .title
        .map(str::trim)
        .filter(|title| !title.is_empty());
    let text = request.thought_text.trim();

    let mut connection = gateway.open_read_write()?;

    // Acquire the write lock before checking whether a conversation exists.
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;

    let current = transaction
        .query_row(
            "SELECT t.title, t.thought_text, t.content_revision,
                    EXISTS (
                        SELECT 1 FROM conversations AS c
                        WHERE c.user_id = t.user_id
                          AND c.thought_id = t.thought_id
                    ),
                    EXISTS (
                        SELECT 1 FROM thought_attachments AS a
                        WHERE a.user_id = t.user_id
                          AND a.thought_id = t.thought_id
                    )
             FROM thoughts AS t
             WHERE t.user_id = ?1 AND t.thought_id = ?2",
            params![request.user_id, request.thought_id],
            |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, bool>(3)?,
                    row.get::<_, bool>(4)?,
                ))
            },
        )
        .optional()?;

    let Some((old_title, old_text, revision, has_conversation, has_attachment)) = current else {
        return Ok(UpdateOutcome::NotFound);
    };

    if has_conversation {
        return Ok(UpdateOutcome::ConversationStarted);
    }

    if text.is_empty() && !has_attachment {
        return Err(UpdateThoughtError::InvalidInput(
            "A thought needs text or at least one attachment.",
        ));
    }

    // An identical save can be acknowledged even with the previous revision.
    if old_title.as_deref() == title && old_text == text {
        return Ok(UpdateOutcome::Unchanged {
            content_revision: revision,
        });
    }

    if revision != request.expected_revision {
        return Ok(UpdateOutcome::RevisionConflict {
            current_revision: revision,
        });
    }

    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| UpdateThoughtError::Clock)?;

    let updated_at_ms =
        i64::try_from(elapsed.as_millis()).map_err(|_| UpdateThoughtError::Clock)?;

    transaction.execute(
        "UPDATE thoughts
         SET title = ?1,
             thought_text = ?2,
             updated_at_ms = max(updated_at_ms, ?3)
         WHERE user_id = ?4 AND thought_id = ?5",
        params![
            title,
            text,
            updated_at_ms,
            request.user_id,
            request.thought_id,
        ],
    )?;

    // Read after the UPDATE so we get the revision set by SQLite's trigger.
    let content_revision = transaction.query_row(
        "SELECT content_revision
         FROM thoughts
         WHERE user_id = ?1 AND thought_id = ?2",
        params![request.user_id, request.thought_id],
        |row| row.get(0),
    )?;

    transaction.commit()?;

    Ok(UpdateOutcome::Updated { content_revision })
}
