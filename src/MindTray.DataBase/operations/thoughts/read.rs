use crate::{DatabaseGateway, OperationResponse};
use rusqlite::{named_params, params, OptionalExtension, Result, Row};
use serde::Serialize;

const MAX_PAGE_SIZE: u32 = 100;

#[derive(Debug, Serialize)]
pub struct ThoughtSummary {
    pub thought_id: String,
    pub title: Option<String>,
    pub thought_text: String,
    pub capture_method: String,
    pub inbox_status: String,
    pub content_revision: i64,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub attachment_count: i64,
}

#[derive(Debug, Serialize)]
pub struct ThoughtAttachment {
    pub attachment_id: String,
    pub file_storage_key: String,
    pub media_type: String,
    pub file_size_bytes: i64,
    pub file_sha256: String,
    pub attached_at_ms: i64,
}

#[derive(Debug, Serialize)]
pub struct ThoughtDetail {
    pub thought: ThoughtSummary,
    pub attachments: Vec<ThoughtAttachment>,
}

#[derive(Debug, Clone, Copy)]
pub enum InboxStatus {
    Inbox,
    Active,
    Archived,
}

impl InboxStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Inbox => "inbox",
            Self::Active => "active",
            Self::Archived => "archived",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum CaptureFilter {
    Tray,
    Desktop,
    Web,
    Snip,
    Import,
}

impl CaptureFilter {
    fn as_str(self) -> &'static str {
        match self {
            Self::Tray => "tray",
            Self::Desktop => "desktop",
            Self::Web => "web",
            Self::Snip => "snip",
            Self::Import => "import",
        }
    }
}

#[derive(Debug, Default)]
pub struct ThoughtFilters<'a> {
    pub inbox_status: Option<InboxStatus>,
    pub capture_method: Option<CaptureFilter>,
    pub search_text: Option<&'a str>,
}

#[derive(Debug, Clone, Copy)]
pub struct ThoughtPage {
    pub limit: u32,
    pub offset: u32,
}

impl Default for ThoughtPage {
    fn default() -> Self {
        Self {
            limit: 30,
            offset: 0,
        }
    }
}

pub fn list_thoughts(
    gateway: &DatabaseGateway,
    correlation_id: &str,
    user_id: &str,
    page: ThoughtPage,
) -> OperationResponse<Vec<ThoughtSummary>> {
    match filter_thoughts_inner(gateway, user_id, ThoughtFilters::default(), page) {
        Ok(thoughts) => OperationResponse::success(
            correlation_id,
            "THOUGHTS_LISTED",
            "Thoughts loaded.",
            thoughts,
        ),
        Err(error) => OperationResponse::error_with_diagnostic(
            correlation_id,
            "DATABASE_ERROR",
            "Could not load thoughts.",
            "list_thoughts",
            error,
        ),
    }
}

pub fn filter_thoughts(
    gateway: &DatabaseGateway,
    correlation_id: &str,
    user_id: &str,
    filters: ThoughtFilters<'_>,
    page: ThoughtPage,
) -> OperationResponse<Vec<ThoughtSummary>> {
    match filter_thoughts_inner(gateway, user_id, filters, page) {
        Ok(thoughts) => OperationResponse::success(
            correlation_id,
            "THOUGHTS_FILTERED",
            "Thoughts loaded.",
            thoughts,
        ),
        Err(error) => OperationResponse::error_with_diagnostic(
            correlation_id,
            "DATABASE_ERROR",
            "Could not load thoughts.",
            "filter_thoughts",
            error,
        ),
    }
}

fn filter_thoughts_inner(
    gateway: &DatabaseGateway,
    user_id: &str,
    filters: ThoughtFilters<'_>,
    page: ThoughtPage,
) -> Result<Vec<ThoughtSummary>> {
    if page.limit == 0 {
        return Ok(Vec::new());
    }

    let connection = gateway.open_read_only()?;
    let status = filters.inbox_status.map(InboxStatus::as_str);
    let capture = filters.capture_method.map(CaptureFilter::as_str);
    let search = filters
        .search_text
        .map(str::trim)
        .filter(|text| !text.is_empty());

    let mut statement = connection.prepare(
        "SELECT t.thought_id, t.title, t.thought_text, t.capture_method,
                t.inbox_status, t.content_revision, t.created_at_ms,
                t.updated_at_ms,
                (
                    SELECT COUNT(*)
                    FROM thought_attachments AS a
                    WHERE a.user_id = t.user_id AND a.thought_id = t.thought_id
                ) AS attachment_count
         FROM thoughts AS t
         WHERE t.user_id = :user_id
           AND (:status IS NULL OR t.inbox_status = :status)
           AND (:capture IS NULL OR t.capture_method = :capture)
           AND (
               :search IS NULL
               OR instr(lower(coalesce(t.title, '')), lower(:search)) > 0
               OR instr(lower(t.thought_text), lower(:search)) > 0
           )
         ORDER BY t.created_at_ms DESC, t.thought_id ASC
         LIMIT :limit OFFSET :offset",
    )?;

    let rows = statement.query_map(
        named_params! {
            ":user_id": user_id,
            ":status": status,
            ":capture": capture,
            ":search": search,
            ":limit": i64::from(page.limit.min(MAX_PAGE_SIZE)),
            ":offset": i64::from(page.offset),
        },
        map_thought,
    )?;

    rows.collect()
}

pub fn get_thought(
    gateway: &DatabaseGateway,
    correlation_id: &str,
    user_id: &str,
    thought_id: &str,
) -> OperationResponse<ThoughtDetail> {
    match get_thought_inner(gateway, user_id, thought_id) {
        Ok(Some(thought)) => {
            OperationResponse::success(correlation_id, "THOUGHT_FOUND", "Thought loaded.", thought)
        }
        Ok(None) => OperationResponse::success_optional(
            correlation_id,
            "THOUGHT_NOT_FOUND",
            "Thought not found.",
            None,
        ),
        Err(error) => OperationResponse::error_with_diagnostic(
            correlation_id,
            "DATABASE_ERROR",
            "Could not load thought.",
            "get_thought",
            error,
        ),
    }
}

fn get_thought_inner(
    gateway: &DatabaseGateway,
    user_id: &str,
    thought_id: &str,
) -> Result<Option<ThoughtDetail>> {
    let mut connection = gateway.open_read_only()?;
    let transaction = connection.transaction()?;

    let thought = transaction
        .query_row(
            "SELECT t.thought_id, t.title, t.thought_text, t.capture_method,
                    t.inbox_status, t.content_revision, t.created_at_ms,
                    t.updated_at_ms,
                    (
                        SELECT COUNT(*)
                        FROM thought_attachments AS a
                        WHERE a.user_id = t.user_id AND a.thought_id = t.thought_id
                    ) AS attachment_count
             FROM thoughts AS t
             WHERE t.user_id = ?1 AND t.thought_id = ?2",
            params![user_id, thought_id],
            map_thought,
        )
        .optional()?;

    let Some(thought) = thought else {
        return Ok(None);
    };

    let attachments = {
        let mut statement = transaction.prepare(
            "SELECT attachment_id, file_storage_key, media_type,
                    file_size_bytes, file_sha256, attached_at_ms
             FROM thought_attachments
             WHERE user_id = ?1 AND thought_id = ?2
             ORDER BY attached_at_ms ASC, attachment_id ASC",
        )?;

        let rows = statement.query_map(params![user_id, thought_id], |row| {
            Ok(ThoughtAttachment {
                attachment_id: row.get("attachment_id")?,
                file_storage_key: row.get("file_storage_key")?,
                media_type: row.get("media_type")?,
                file_size_bytes: row.get("file_size_bytes")?,
                file_sha256: row.get("file_sha256")?,
                attached_at_ms: row.get("attached_at_ms")?,
            })
        })?;

        rows.collect::<Result<Vec<_>>>()?
    };

    transaction.commit()?;
    Ok(Some(ThoughtDetail {
        thought,
        attachments,
    }))
}

fn map_thought(row: &Row<'_>) -> Result<ThoughtSummary> {
    Ok(ThoughtSummary {
        thought_id: row.get("thought_id")?,
        title: row.get("title")?,
        thought_text: row.get("thought_text")?,
        capture_method: row.get("capture_method")?,
        inbox_status: row.get("inbox_status")?,
        content_revision: row.get("content_revision")?,
        created_at_ms: row.get("created_at_ms")?,
        updated_at_ms: row.get("updated_at_ms")?,
        attachment_count: row.get("attachment_count")?,
    })
}
