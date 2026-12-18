use crate::{DatabaseGateway, OperationResponse};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::Serialize;
use std::error::Error;
use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, PartialEq, Eq)]
pub struct NewAttachment {
    pub attachment_id: String,
    pub file_storage_key: String,
    pub media_type: String,
    pub file_size_bytes: i64,
    pub file_sha256: String,
}

pub struct CreateThought<'a> {
    pub thought_id: &'a str,
    pub user_id: &'a str,
    pub title: Option<&'a str>,
    pub thought_text: &'a str,
    pub capture_method: CaptureMethod,
    pub attachments: &'a [NewAttachment],
}

#[derive(Clone, Copy)]
pub enum CaptureMethod {
    Tray,
    Desktop,
    Snip,
}

impl CaptureMethod {
    fn as_str(self) -> &'static str {
        match self {
            Self::Tray => "tray",
            Self::Desktop => "desktop",
            Self::Snip => "snip",
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CreateOutcome {
    Created,
    AlreadySaved,
}

#[derive(Debug)]
pub enum CreateThoughtError {
    InvalidInput(&'static str),
    ThoughtIdConflict,
    Clock,
    Database(rusqlite::Error),
}

impl fmt::Display for CreateThoughtError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(message) => formatter.write_str(message),
            Self::ThoughtIdConflict => formatter.write_str("The thought ID is already in use."),
            Self::Clock => formatter.write_str("Could not determine the creation time."),
            Self::Database(error) => write!(formatter, "Could not save thought: {error}"),
        }
    }
}

impl Error for CreateThoughtError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Database(error) => Some(error),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for CreateThoughtError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(error)
    }
}

pub fn create_thought(
    gateway: &DatabaseGateway,
    correlation_id: &str,
    request: CreateThought<'_>,
) -> OperationResponse<CreateOutcome> {
    match create_thought_inner(gateway, request) {
        Ok(CreateOutcome::Created) => OperationResponse::success(
            correlation_id,
            "THOUGHT_CREATED",
            "Thought created.",
            CreateOutcome::Created,
        ),
        Ok(CreateOutcome::AlreadySaved) => OperationResponse::success(
            correlation_id,
            "THOUGHT_ALREADY_SAVED",
            "Thought was already saved.",
            CreateOutcome::AlreadySaved,
        ),
        Err(CreateThoughtError::InvalidInput(message)) => {
            OperationResponse::error(correlation_id, "INVALID_INPUT", message)
        }
        Err(CreateThoughtError::ThoughtIdConflict) => OperationResponse::error(
            correlation_id,
            "THOUGHT_ID_CONFLICT",
            "The thought ID is already in use.",
        ),
        Err(CreateThoughtError::Clock) => OperationResponse::error(
            correlation_id,
            "CLOCK_ERROR",
            "Could not determine the creation time.",
        ),
        Err(CreateThoughtError::Database(error)) => OperationResponse::error_with_diagnostic(
            correlation_id,
            "DATABASE_ERROR",
            "Could not save thought.",
            "create_thought",
            error,
        ),
    }
}

fn create_thought_inner(
    gateway: &DatabaseGateway,
    request: CreateThought<'_>,
) -> Result<CreateOutcome, CreateThoughtError> {
    let title = request
        .title
        .map(str::trim)
        .filter(|title| !title.is_empty());
    let text = request.thought_text.trim();
    let capture_method = request.capture_method.as_str();

    if !is_uuid(request.thought_id) || request.user_id.trim().is_empty() {
        return Err(CreateThoughtError::InvalidInput(
            "A thought UUID and a user ID are required.",
        ));
    }

    if text.is_empty() && request.attachments.is_empty() {
        return Err(CreateThoughtError::InvalidInput(
            "Add thought text or at least one attachment.",
        ));
    }

    for attachment in request.attachments {
        if !is_uuid(&attachment.attachment_id)
            || attachment.file_storage_key.trim().is_empty()
            || attachment.media_type.trim().is_empty()
            || attachment.file_size_bytes <= 0
            || attachment.file_sha256.len() != 64
            || !attachment
                .file_sha256
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(CreateThoughtError::InvalidInput(
                "An attachment has invalid file metadata.",
            ));
        }
    }

    let mut connection = gateway.open_read_write()?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;

    let existing = transaction
        .query_row(
            "SELECT user_id, title, thought_text, capture_method
             FROM thoughts
             WHERE thought_id = ?1",
            [request.thought_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            },
        )
        .optional()?;

    if let Some((owner, saved_title, saved_text, saved_method)) = existing {
        if owner != request.user_id
            || saved_title.as_deref() != title
            || saved_text != text
            || saved_method != capture_method
        {
            return Err(CreateThoughtError::ThoughtIdConflict);
        }

        let saved_attachments = {
            let mut statement = transaction.prepare(
                "SELECT attachment_id, file_storage_key, media_type,
                        file_size_bytes, file_sha256
                 FROM thought_attachments
                 WHERE user_id = ?1 AND thought_id = ?2
                 ORDER BY attachment_id",
            )?;

            let rows =
                statement.query_map(params![request.user_id, request.thought_id], |row| {
                    Ok(NewAttachment {
                        attachment_id: row.get(0)?,
                        file_storage_key: row.get(1)?,
                        media_type: row.get(2)?,
                        file_size_bytes: row.get(3)?,
                        file_sha256: row.get(4)?,
                    })
                })?;

            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };

        let mut requested_attachments: Vec<_> = request.attachments.iter().collect();
        requested_attachments
            .sort_unstable_by(|left, right| left.attachment_id.cmp(&right.attachment_id));

        if !saved_attachments.iter().eq(requested_attachments) {
            return Err(CreateThoughtError::ThoughtIdConflict);
        }

        transaction.commit()?;
        return Ok(CreateOutcome::AlreadySaved);
    }

    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| CreateThoughtError::Clock)?;
    let created_at_ms =
        i64::try_from(elapsed.as_millis()).map_err(|_| CreateThoughtError::Clock)?;

    transaction.execute(
        "INSERT INTO thoughts (
            thought_id, user_id, title, thought_text, capture_method,
            created_at_ms, updated_at_ms
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![
            request.thought_id,
            request.user_id,
            title,
            text,
            capture_method,
            created_at_ms,
        ],
    )?;

    for attachment in request.attachments {
        transaction.execute(
            "INSERT INTO thought_attachments (
                attachment_id, user_id, thought_id, file_storage_key,
                media_type, file_size_bytes, file_sha256, attached_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                attachment.attachment_id,
                request.user_id,
                request.thought_id,
                attachment.file_storage_key,
                attachment.media_type,
                attachment.file_size_bytes,
                attachment.file_sha256,
                created_at_ms,
            ],
        )?;
    }

    transaction.commit()?;
    Ok(CreateOutcome::Created)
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
