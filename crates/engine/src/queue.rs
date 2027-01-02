use serde::{Deserialize, Serialize};
use specta::Type;

use crate::error::EngineError;

/// Default built-in queue identifiers.
pub const DEFAULT_MAIN_QUEUE_ID: &str = "main";
pub const DEFAULT_NIGHT_QUEUE_ID: &str = "night";

/// Persistent named download queue with independent concurrency and rate limit policies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DownloadQueue {
    pub id: String,
    pub name: String,
    pub max_concurrent: u8,
    pub speed_limit_kbps: Option<u64>,
    pub position: i32,
    pub is_builtin: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

impl DownloadQueue {
    /// Validates queue name, concurrency bounds, and optional speed limit.
    pub fn validate(&self) -> Result<(), EngineError> {
        if self.id.trim().is_empty() {
            return Err(EngineError::InvalidInput(
                "queue id cannot be empty".to_owned(),
            ));
        }
        if self.name.trim().is_empty() {
            return Err(EngineError::InvalidInput(
                "queue name cannot be empty".to_owned(),
            ));
        }
        if self.max_concurrent == 0 || self.max_concurrent > 32 {
            return Err(EngineError::InvalidInput(
                "queue maxConcurrent must be between 1 and 32".to_owned(),
            ));
        }
        if matches!(self.speed_limit_kbps, Some(0)) {
            return Err(EngineError::InvalidInput(
                "queue speedLimitKbps must be greater than 0 when set".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Returns the default built-in named queues seeded into every fresh DropDock database.
pub fn builtin_queues(now_ms: i64) -> Vec<DownloadQueue> {
    vec![
        DownloadQueue {
            id: DEFAULT_MAIN_QUEUE_ID.to_owned(),
            name: "Main Queue".to_owned(),
            max_concurrent: 3,
            speed_limit_kbps: None,
            position: 0,
            is_builtin: true,
            created_at: now_ms,
            updated_at: now_ms,
        },
        DownloadQueue {
            id: DEFAULT_NIGHT_QUEUE_ID.to_owned(),
            name: "Night Queue".to_owned(),
            max_concurrent: 2,
            speed_limit_kbps: None,
            position: 1,
            is_builtin: true,
            created_at: now_ms,
            updated_at: now_ms,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_queues_validate_and_reject_invalid_bounds() {
        let seeded = builtin_queues(1_700_000_000_000);
        assert_eq!(seeded.len(), 2);
        for q in &seeded {
            assert!(q.validate().is_ok());
        }

        let mut bad = seeded[0].clone();
        bad.max_concurrent = 0;
        assert!(bad.validate().is_err());
        bad.max_concurrent = 4;
        bad.speed_limit_kbps = Some(0);
        assert!(bad.validate().is_err());
        bad.speed_limit_kbps = Some(512);
        bad.name = "   ".to_owned();
        assert!(bad.validate().is_err());
    }
}
