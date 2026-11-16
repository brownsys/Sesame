use crate::context::UnprotectedContext;
use crate::policy::{Reason, SimplePolicy};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StrictPolicy {}

impl StrictPolicy {
    pub fn new() -> Self {
        Self {}
    }
}

impl Default for StrictPolicy {
    fn default() -> Self {
        Self::new()
    }
}

impl SimplePolicy for StrictPolicy {
    fn simple_name(&self) -> String {
        String::from("StrictPolicy")
    }

    fn simple_check(&self, _context: &UnprotectedContext, _reason: Reason<'_>) -> bool {
        false
    }

    fn simple_join_direct(&mut self, _other: &mut Self) {}
}
