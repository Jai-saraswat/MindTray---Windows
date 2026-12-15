-- MindTray initial migration. SQLite 3.38+ with JSON functions.
-- Enable PRAGMA foreign_keys = ON for every connection before any transaction.
-- Apply once through the Rust migration runner in a transaction.
-- IDs are application-generated UUID strings. Timestamps are UTC Unix milliseconds.

CREATE TABLE users (
    "user_id" TEXT PRIMARY KEY,
    display_name TEXT NOT NULL CHECK (length(trim(display_name)) > 0),
    email TEXT,
    "created_at_ms" INTEGER NOT NULL
) STRICT;

CREATE TABLE user_settings (
    user_id TEXT PRIMARY KEY REFERENCES users("user_id") ON DELETE CASCADE,
    "appearance_mode" TEXT NOT NULL DEFAULT 'system' CHECK ("appearance_mode" IN ('system','light','dark')),
    tray_suggestions_enabled INTEGER NOT NULL DEFAULT 1 CHECK (tray_suggestions_enabled IN (0,1)),
    launch_at_sign_in INTEGER NOT NULL DEFAULT 0 CHECK (launch_at_sign_in IN (0,1)),
    "default_report_export_folder" TEXT
) STRICT;

CREATE TABLE thoughts (
    "thought_id" TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users("user_id") ON DELETE CASCADE,
    title TEXT,
    "thought_text" TEXT NOT NULL DEFAULT '',
    "capture_method" TEXT NOT NULL CHECK ("capture_method" IN ('tray','desktop','web','snip','import')),
    "inbox_status" TEXT NOT NULL DEFAULT 'inbox' CHECK ("inbox_status" IN ('inbox','active','archived')),
    "legacy_import_key" TEXT,
    "content_revision" INTEGER NOT NULL DEFAULT 1 CHECK ("content_revision" > 0),
    "created_at_ms" INTEGER NOT NULL,
    "updated_at_ms" INTEGER NOT NULL CHECK ("updated_at_ms" >= "created_at_ms"),
    UNIQUE (user_id,"thought_id"),
    UNIQUE (user_id,"legacy_import_key")
) STRICT;

CREATE TABLE thought_attachments (
    "attachment_id" TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    thought_id TEXT NOT NULL,
    "file_storage_key" TEXT NOT NULL UNIQUE,
    "media_type" TEXT NOT NULL,
    "file_size_bytes" INTEGER NOT NULL CHECK ("file_size_bytes" > 0),
    "file_sha256" TEXT NOT NULL CHECK (length("file_sha256") = 64 AND "file_sha256" NOT GLOB '*[^0-9a-f]*'),
    "attached_at_ms" INTEGER NOT NULL,
    FOREIGN KEY (user_id,thought_id) REFERENCES thoughts(user_id,"thought_id") ON DELETE CASCADE
) STRICT;

CREATE TABLE conversations (
    "conversation_id" TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    thought_id TEXT NOT NULL,
    "topic_title" TEXT,
    "conversation_purpose" TEXT NOT NULL CHECK ("conversation_purpose" IN ('reflection','clarification','research')),
    "content_revision" INTEGER NOT NULL DEFAULT 1 CHECK ("content_revision" > 0),
    "created_at_ms" INTEGER NOT NULL,
    UNIQUE (user_id,"conversation_id"),
    FOREIGN KEY (user_id,thought_id) REFERENCES thoughts(user_id,"thought_id") ON DELETE CASCADE
) STRICT;

CREATE TABLE messages (
    "message_id" TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    conversation_id TEXT NOT NULL,
    "message_sequence" INTEGER NOT NULL CHECK ("message_sequence" > 0),
    "author_role" TEXT NOT NULL CHECK ("author_role" IN ('user','assistant')),
    "message_text" TEXT NOT NULL CHECK (length(trim("message_text")) > 0),
    "sent_at_ms" INTEGER NOT NULL,
    UNIQUE (user_id,conversation_id,"message_sequence"),
    FOREIGN KEY (user_id,conversation_id) REFERENCES conversations(user_id,"conversation_id") ON DELETE CASCADE
) STRICT;

CREATE TRIGGER thoughts_bump_revision AFTER UPDATE OF title,"thought_text" ON thoughts
WHEN OLD.title IS NOT NEW.title OR OLD."thought_text" IS NOT NEW."thought_text"
BEGIN
    UPDATE thoughts SET "content_revision" = OLD."content_revision" + 1 WHERE "thought_id" = NEW."thought_id";
END;

CREATE TRIGGER conversations_bump_revision AFTER UPDATE OF "topic_title","conversation_purpose" ON conversations
WHEN OLD."topic_title" IS NOT NEW."topic_title" OR OLD."conversation_purpose" IS NOT NEW."conversation_purpose"
BEGIN
    UPDATE conversations SET "content_revision" = OLD."content_revision" + 1 WHERE "conversation_id" = NEW."conversation_id";
END;

CREATE TRIGGER messages_keep_position BEFORE UPDATE OF user_id,conversation_id,"message_sequence" ON messages
WHEN OLD.user_id IS NOT NEW.user_id OR OLD.conversation_id IS NOT NEW.conversation_id
    OR OLD."message_sequence" IS NOT NEW."message_sequence"
BEGIN
    SELECT RAISE(ABORT, 'message ownership and sequence are immutable');
END;

CREATE TRIGGER messages_insert_revision AFTER INSERT ON messages
BEGIN
    UPDATE conversations SET "content_revision" = "content_revision" + 1 WHERE "conversation_id" = NEW.conversation_id;
END;

CREATE TRIGGER messages_edit_revision AFTER UPDATE OF "author_role","message_text" ON messages
WHEN OLD."author_role" IS NOT NEW."author_role" OR OLD."message_text" IS NOT NEW."message_text"
BEGIN
    UPDATE conversations SET "content_revision" = "content_revision" + 1 WHERE "conversation_id" = NEW.conversation_id;
END;

CREATE TRIGGER messages_delete_revision AFTER DELETE ON messages
BEGIN
    UPDATE conversations SET "content_revision" = "content_revision" + 1 WHERE "conversation_id" = OLD.conversation_id;
END;

CREATE TABLE embedding_models (
    "embedding_model_id" TEXT PRIMARY KEY,
    "provider_name" TEXT NOT NULL,
    model_name TEXT NOT NULL,
    model_version TEXT NOT NULL,
    "vector_dimensions" INTEGER NOT NULL CHECK ("vector_dimensions" BETWEEN 1 AND 65536),
    UNIQUE ("provider_name",model_name,model_version,"vector_dimensions"),
    UNIQUE ("embedding_model_id","vector_dimensions")
) STRICT;

-- Embedding vectors use packed little-endian float32 values.

CREATE TABLE embeddings (
    "embedding_id" TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    thought_id TEXT,
    conversation_id TEXT,
    "embedding_kind" TEXT NOT NULL CHECK ("embedding_kind" IN ('thought','conversation_topic','conversation_messages','message_chunk')),
    "first_message_sequence" INTEGER,
    "last_message_sequence" INTEGER,
    "embedding_model_id" TEXT NOT NULL,
    "vector_dimensions" INTEGER NOT NULL,
    "source_content_revision" INTEGER NOT NULL CHECK ("source_content_revision" > 0),
    "embedding_vector" BLOB NOT NULL CHECK (length("embedding_vector") = 4 * "vector_dimensions"),
    "embedded_at_ms" INTEGER NOT NULL,
    CHECK (
        ("embedding_kind" = 'thought' AND thought_id IS NOT NULL AND conversation_id IS NULL
            AND "first_message_sequence" IS NULL AND "last_message_sequence" IS NULL)
        OR
        ("embedding_kind" IN ('conversation_topic','conversation_messages') AND thought_id IS NULL
            AND conversation_id IS NOT NULL AND "first_message_sequence" IS NULL AND "last_message_sequence" IS NULL)
        OR
        ("embedding_kind" = 'message_chunk' AND thought_id IS NULL AND conversation_id IS NOT NULL
            AND "first_message_sequence" IS NOT NULL AND "last_message_sequence" IS NOT NULL
            AND "first_message_sequence" <= "last_message_sequence")
    ),
    FOREIGN KEY (user_id,thought_id) REFERENCES thoughts(user_id,"thought_id") ON DELETE CASCADE,
    FOREIGN KEY (user_id,conversation_id) REFERENCES conversations(user_id,"conversation_id") ON DELETE CASCADE,
    FOREIGN KEY (user_id,conversation_id,"first_message_sequence")
        REFERENCES messages(user_id,conversation_id,"message_sequence") ON DELETE CASCADE,
    FOREIGN KEY (user_id,conversation_id,"last_message_sequence")
        REFERENCES messages(user_id,conversation_id,"message_sequence") ON DELETE CASCADE,
    FOREIGN KEY ("embedding_model_id","vector_dimensions") REFERENCES embedding_models("embedding_model_id","vector_dimensions")
) STRICT;

CREATE UNIQUE INDEX embeddings_thought_unique
    ON embeddings(user_id,thought_id,"embedding_model_id") WHERE "embedding_kind" = 'thought';

CREATE UNIQUE INDEX embeddings_conversation_unique
    ON embeddings(user_id,conversation_id,"embedding_model_id","embedding_kind")
    WHERE "embedding_kind" IN ('conversation_topic','conversation_messages');

CREATE UNIQUE INDEX embeddings_chunk_unique
    ON embeddings(user_id,conversation_id,"embedding_model_id","first_message_sequence","last_message_sequence")
    WHERE "embedding_kind" = 'message_chunk';

-- Scope this view by the authenticated user and embedding model before ranking.

CREATE VIEW current_embeddings AS
SELECT e.* FROM embeddings AS e
JOIN thoughts AS t ON t.user_id = e.user_id AND t."thought_id" = e.thought_id
WHERE e."embedding_kind" = 'thought' AND e."source_content_revision" = t."content_revision"
UNION ALL
SELECT e.* FROM embeddings AS e
JOIN conversations AS c ON c.user_id = e.user_id AND c."conversation_id" = e.conversation_id
WHERE e."embedding_kind" <> 'thought' AND e."source_content_revision" = c."content_revision";

CREATE TABLE agent_profiles (
    "agent_profile_id" TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users("user_id") ON DELETE CASCADE,
    "profile_name" TEXT NOT NULL,
    "archived_at_ms" INTEGER,
    "created_at_ms" INTEGER NOT NULL,
    UNIQUE (user_id,"agent_profile_id")
) STRICT;

CREATE TABLE agent_profile_versions (
    "agent_profile_version_id" TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    "agent_profile_id" TEXT NOT NULL,
    "version_number" INTEGER NOT NULL CHECK ("version_number" > 0),
    "model_provider" TEXT NOT NULL,
    "model_name" TEXT NOT NULL,
    "agent_instructions" TEXT NOT NULL DEFAULT '',
    "credential_reference" TEXT,
    "default_settings_json" TEXT NOT NULL DEFAULT '{}' CHECK (json_valid("default_settings_json") AND json_type("default_settings_json") = 'object'),
    "created_at_ms" INTEGER NOT NULL,
    UNIQUE (user_id,"agent_profile_version_id"),
    UNIQUE (user_id,"agent_profile_id","version_number"),
    FOREIGN KEY (user_id,"agent_profile_id") REFERENCES agent_profiles(user_id,"agent_profile_id") ON DELETE CASCADE
) STRICT;

CREATE TRIGGER agent_versions_immutable BEFORE UPDATE ON agent_profile_versions
BEGIN
    SELECT RAISE(ABORT, 'create a new agent profile version');
END;

CREATE TABLE agent_runs (
    "agent_run_id" TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    thought_id TEXT NOT NULL,
    "agent_profile_version_id" TEXT NOT NULL,
    "start_request_key" TEXT NOT NULL,
    "research_brief" TEXT NOT NULL CHECK (length(trim("research_brief")) > 0),
    approved_settings_json TEXT NOT NULL
        CHECK (json_valid(approved_settings_json) AND json_type(approved_settings_json) = 'object'),
    "run_status" TEXT NOT NULL DEFAULT 'queued'
        CHECK ("run_status" IN ('queued','running','completed','partial','cancelled','failed','interrupted')),
    "max_runtime_ms" INTEGER NOT NULL CHECK ("max_runtime_ms" > 0),
    max_tool_calls INTEGER NOT NULL CHECK (max_tool_calls >= 0),
    max_output_tokens INTEGER CHECK (max_output_tokens > 0),
    "estimated_cost_limit_micros" INTEGER CHECK ("estimated_cost_limit_micros" >= 0),
    "cost_currency_code" TEXT CHECK (length("cost_currency_code") = 3),
    "queued_at_ms" INTEGER NOT NULL,
    "started_at_ms" INTEGER CHECK ("started_at_ms" >= "queued_at_ms"),
    "finished_at_ms" INTEGER CHECK ("finished_at_ms" >= coalesce("started_at_ms","queued_at_ms")),
    stop_reason TEXT,
    CHECK (("estimated_cost_limit_micros" IS NULL) = ("cost_currency_code" IS NULL)),
    CHECK (
        ("run_status" = 'queued' AND "started_at_ms" IS NULL AND "finished_at_ms" IS NULL AND stop_reason IS NULL)
        OR ("run_status" = 'running' AND "started_at_ms" IS NOT NULL AND "finished_at_ms" IS NULL AND stop_reason IS NULL)
        OR ("run_status" IN ('completed','partial','cancelled','failed','interrupted')
            AND "finished_at_ms" IS NOT NULL AND stop_reason IS NOT NULL)
    ),
    UNIQUE (user_id,"agent_run_id"),
    UNIQUE (user_id,thought_id,"agent_run_id"),
    UNIQUE (user_id,"start_request_key"),
    FOREIGN KEY (user_id,thought_id) REFERENCES thoughts(user_id,"thought_id") ON DELETE CASCADE,
    FOREIGN KEY (user_id,"agent_profile_version_id") REFERENCES agent_profile_versions(user_id,"agent_profile_version_id")
        DEFERRABLE INITIALLY DEFERRED
) STRICT;

CREATE TRIGGER agent_run_approval_immutable
BEFORE UPDATE OF user_id,thought_id,"agent_profile_version_id","start_request_key","research_brief",approved_settings_json,
                 "max_runtime_ms",max_tool_calls,max_output_tokens,"estimated_cost_limit_micros","cost_currency_code","queued_at_ms"
ON agent_runs
BEGIN
    SELECT RAISE(ABORT, 'approved run inputs are immutable');
END;

CREATE TRIGGER agent_run_transition BEFORE UPDATE OF "run_status" ON agent_runs
WHEN OLD."run_status" <> NEW."run_status"
  AND NOT (
    (OLD."run_status" = 'queued' AND NEW."run_status" IN ('running','cancelled','failed'))
    OR (OLD."run_status" = 'running' AND NEW."run_status" IN ('completed','partial','cancelled','failed','interrupted'))
  )
BEGIN
    SELECT RAISE(ABORT, 'invalid agent run state transition');
END;

CREATE TABLE agent_run_events (
    user_id TEXT NOT NULL,
    "agent_run_id" TEXT NOT NULL,
    "event_sequence" INTEGER NOT NULL CHECK ("event_sequence" > 0),
    event_type TEXT NOT NULL,
    "event_details_json" TEXT NOT NULL DEFAULT '{}' CHECK (json_valid("event_details_json") AND json_type("event_details_json") = 'object'),
    "recorded_at_ms" INTEGER NOT NULL,
    PRIMARY KEY (user_id,"agent_run_id","event_sequence"),
    FOREIGN KEY (user_id,"agent_run_id") REFERENCES agent_runs(user_id,"agent_run_id") ON DELETE CASCADE
) STRICT;

CREATE TABLE agent_run_sources (
    user_id TEXT NOT NULL,
    "agent_run_id" TEXT NOT NULL,
    citation_number INTEGER NOT NULL CHECK (citation_number > 0),
    url TEXT NOT NULL,
    title TEXT,
    excerpt TEXT,
    "fetched_at_ms" INTEGER NOT NULL,
    PRIMARY KEY (user_id,"agent_run_id",citation_number),
    UNIQUE (user_id,"agent_run_id",url),
    FOREIGN KEY (user_id,"agent_run_id") REFERENCES agent_runs(user_id,"agent_run_id") ON DELETE CASCADE
) STRICT;

CREATE TABLE agent_reports (
    "report_id" TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    "agent_run_id" TEXT NOT NULL,
    "report_markdown" TEXT NOT NULL,
    "report_completeness" TEXT NOT NULL CHECK ("report_completeness" IN ('complete','partial')),
    "created_at_ms" INTEGER NOT NULL,
    UNIQUE (user_id,"report_id"),
    UNIQUE (user_id,"agent_run_id"),
    FOREIGN KEY (user_id,"agent_run_id") REFERENCES agent_runs(user_id,"agent_run_id") ON DELETE CASCADE
) STRICT;

CREATE TABLE report_exports (
    "export_id" TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    report_id TEXT NOT NULL,
    "destination_file_path" TEXT NOT NULL,
    "export_status" TEXT NOT NULL CHECK ("export_status" IN ('pending','exported','failed')),
    "requested_at_ms" INTEGER NOT NULL,
    "finished_at_ms" INTEGER,
    error_code TEXT,
    CHECK (
        ("export_status" = 'pending' AND "finished_at_ms" IS NULL AND error_code IS NULL)
        OR ("export_status" = 'exported' AND "finished_at_ms" IS NOT NULL AND error_code IS NULL)
        OR ("export_status" = 'failed' AND "finished_at_ms" IS NOT NULL AND error_code IS NOT NULL)
    ),
    FOREIGN KEY (user_id,report_id) REFERENCES agent_reports(user_id,"report_id") ON DELETE CASCADE
) STRICT;

CREATE TABLE reminders (
    "reminder_id" TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    thought_id TEXT NOT NULL,
    "agent_run_id" TEXT,
    "reminder_kind" TEXT NOT NULL CHECK ("reminder_kind" IN ('revisit','research_ready')),
    "due_at_ms" INTEGER NOT NULL,
    "reminder_status" TEXT NOT NULL DEFAULT 'pending'
        CHECK ("reminder_status" IN ('pending','delivered','dismissed')),
    "created_at_ms" INTEGER NOT NULL,
    "delivered_at_ms" INTEGER,
    "dismissed_at_ms" INTEGER,
    CHECK (("reminder_kind" = 'research_ready') = ("agent_run_id" IS NOT NULL)),
    CHECK ("reminder_status" <> 'delivered' OR "delivered_at_ms" IS NOT NULL),
    CHECK (("reminder_status" = 'dismissed') = ("dismissed_at_ms" IS NOT NULL)),
    UNIQUE (user_id,"agent_run_id","reminder_kind"),
    FOREIGN KEY (user_id,thought_id) REFERENCES thoughts(user_id,"thought_id") ON DELETE CASCADE,
    FOREIGN KEY (user_id,thought_id,"agent_run_id") REFERENCES agent_runs(user_id,thought_id,"agent_run_id") ON DELETE CASCADE
) STRICT;

CREATE INDEX thoughts_inbox ON thoughts(user_id,"inbox_status","created_at_ms" DESC,"thought_id");

CREATE INDEX attachments_by_thought ON thought_attachments(user_id,thought_id);

CREATE INDEX conversations_by_thought ON conversations(user_id,thought_id,"created_at_ms");

CREATE INDEX embeddings_search ON embeddings(user_id,"embedding_model_id","embedding_kind");

CREATE INDEX embeddings_by_thought ON embeddings(user_id,thought_id);

CREATE INDEX embeddings_by_conversation ON embeddings(user_id,conversation_id);

CREATE INDEX embeddings_chunk_end ON embeddings(user_id,conversation_id,"last_message_sequence");

CREATE INDEX embeddings_by_model ON embeddings("embedding_model_id","vector_dimensions");

CREATE INDEX runs_queue ON agent_runs("run_status","queued_at_ms","agent_run_id");

CREATE INDEX runs_by_thought ON agent_runs(user_id,thought_id,"queued_at_ms" DESC);

CREATE INDEX runs_by_version ON agent_runs(user_id,"agent_profile_version_id");

CREATE INDEX exports_by_report ON report_exports(user_id,report_id);

CREATE INDEX reminders_due ON reminders(user_id,"reminder_status","due_at_ms");

CREATE INDEX reminders_by_thought ON reminders(user_id,thought_id);
