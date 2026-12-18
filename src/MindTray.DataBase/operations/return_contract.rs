use serde::Serialize;
use std::fmt::Display;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OperationStatus {
    Success,
    Error,
}

#[derive(Debug, Serialize)]
pub struct OperationResponse<T> {
    pub status: OperationStatus,
    pub code: String,
    pub status_message: String,
    pub result: Option<T>,
    pub correlation_id: String,
}

impl<T> OperationResponse<T> {
    pub fn success(
        correlation_id: impl Into<String>,
        code: impl Into<String>,
        status_message: impl Into<String>,
        result: T,
    ) -> Self {
        let correlation_id = correlation_id.into();
        let code = code.into();
        let status_message = status_message.into();
        log::debug!(
            target: "mindtray_database",
            "status=success code={} correlation_id={}",
            code,
            correlation_id
        );

        Self {
            status: OperationStatus::Success,
            code,
            status_message,
            result: Some(result),
            correlation_id,
        }
    }

    pub fn success_optional(
        correlation_id: impl Into<String>,
        code: impl Into<String>,
        status_message: impl Into<String>,
        result: Option<T>,
    ) -> Self {
        let correlation_id = correlation_id.into();
        let code = code.into();
        let status_message = status_message.into();
        log::debug!(
            target: "mindtray_database",
            "status=success code={} correlation_id={}",
            code,
            correlation_id
        );

        Self {
            status: OperationStatus::Success,
            code,
            status_message,
            result,
            correlation_id,
        }
    }

    pub fn error(
        correlation_id: impl Into<String>,
        code: impl Into<String>,
        status_message: impl Into<String>,
    ) -> Self {
        let correlation_id = correlation_id.into();
        let code = code.into();
        let status_message = status_message.into();
        log::warn!(
            target: "mindtray_database",
            "status=error code={} correlation_id={} status_message={}",
            code,
            correlation_id,
            status_message
        );

        Self {
            status: OperationStatus::Error,
            code,
            status_message,
            result: None,
            correlation_id,
        }
    }

    pub fn error_with_diagnostic(
        correlation_id: impl Into<String>,
        code: impl Into<String>,
        status_message: impl Into<String>,
        operation: &str,
        diagnostic: impl Display,
    ) -> Self {
        let correlation_id = correlation_id.into();
        let code = code.into();
        log::error!(
            target: "mindtray_database",
            "operation={} code={} correlation_id={} diagnostic={}",
            operation,
            code,
            correlation_id,
            diagnostic
        );

        Self::error(correlation_id, code, status_message)
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error>
    where
        T: Serialize,
    {
        serde_json::to_string(self)
    }
}
