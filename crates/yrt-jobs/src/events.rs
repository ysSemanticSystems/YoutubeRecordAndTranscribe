use serde::{Deserialize, Serialize};
use uuid::Uuid;
use yrt_core::Job;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum JobEvent {
    JobUpdated { job: Job },
    JobLog { job_id: Uuid, message: String },
}
