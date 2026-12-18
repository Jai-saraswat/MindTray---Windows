#[path = "scripts/gateway.rs"]
mod gateway;

pub use gateway::DatabaseGateway;

#[path = "operations/return_contract.rs"]
pub mod return_contract;
pub use return_contract::{OperationResponse, OperationStatus};

#[path = "operations/profile/mod.rs"]
pub mod profiles;

#[path = "operations/profile_settings/mod.rs"]
pub mod profile_settings;

#[path = "operations/thoughts/create.rs"]
mod thought_create;
#[path = "operations/thoughts/delete.rs"]
mod thought_delete;
#[path = "operations/thoughts/read.rs"]
mod thought_read;
#[path = "operations/thoughts/update.rs"]
mod thought_update;

pub mod thoughts {
    pub use crate::thought_create::{
        create_thought, CaptureMethod, CreateOutcome, CreateThought, CreateThoughtError,
        NewAttachment,
    };
    pub use crate::thought_delete::{delete_thought, DeleteOutcome};
    pub use crate::thought_read::{
        filter_thoughts, get_thought, list_thoughts, CaptureFilter, InboxStatus, ThoughtAttachment,
        ThoughtDetail, ThoughtFilters, ThoughtPage, ThoughtSummary,
    };
    pub use crate::thought_update::{
        update_thought, UpdateOutcome, UpdateThought, UpdateThoughtError,
    };
}
