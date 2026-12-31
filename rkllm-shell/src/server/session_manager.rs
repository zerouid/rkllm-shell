//! Per-model session management for conversation history.
//!
//! Mirrors the v2.0 reference server's `SessionManager` with `n_session` slots
//! (1–16). Sessions are keyed per loaded model and support `session_id`,
//! `id_slot`, and `X-Session-Id` resolution with `session_mode` (auto/append/replace).

use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// A single session slot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Slot {
    /// Bound session ID (empty if slot is free)
    pub session_id: String,
    /// Whether the slot is occupied
    pub occupied: bool,
    /// Conversation history messages
    pub messages: Vec<serde_json::Value>,
    /// Slot state: "idle" or "generating"
    pub state: String,
    /// Whether inference is currently processing
    pub processing: bool,
    /// Prompt token count from last generation
    pub prompt_tokens: usize,
    /// Last update timestamp (Unix seconds)
    pub updated_at: u64,
}

impl Default for Slot {
    fn default() -> Self {
        Self {
            session_id: String::new(),
            occupied: false,
            messages: Vec::new(),
            state: "idle".to_string(),
            processing: false,
            prompt_tokens: 0,
            updated_at: now_secs(),
        }
    }
}

/// Snapshot of a slot's status (for `/slots` endpoint).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSnapshot {
    pub id_slot: usize,
    pub state: String,
    pub is_processing: bool,
    pub session_bound: bool,
    pub prompt_tokens: usize,
    pub updated_at: u64,
}

/// Manages a fixed set of session slots for conversation history.
///
/// Slot assignment for a new `session_id` uses FNV-1a hashing with linear
/// probing, matching the v2.0 reference server behavior.
pub struct SessionManager {
    slots: Mutex<Vec<Slot>>,
}

impl SessionManager {
    /// Create a new session manager with `count` slots (1–16).
    pub fn new(count: usize) -> Self {
        let count = count.clamp(1, 16);
        Self {
            slots: Mutex::new(vec![Slot::default(); count]),
        }
    }

    /// Total number of slots.
    #[allow(dead_code)]
    pub fn count(&self) -> usize {
        self.slots.lock().map(|s| s.len()).unwrap_or(0)
    }

    /// Check if a slot index is valid.
    pub fn valid(&self, id_slot: usize) -> bool {
        self.slots.lock().map(|s| id_slot < s.len()).unwrap_or(false)
    }

    /// Resolve a slot for a `session_id`. Returns an existing slot if the
    /// session is already bound, or allocates a free slot via FNV-1a hash
    /// with linear probing. Returns `None` if all slots are occupied.
    pub fn resolve_slot(&self, session_id: &str) -> Option<usize> {
        let slots = self.slots.lock().ok()?;

        // Check if session already bound
        for (i, slot) in slots.iter().enumerate() {
            if slot.occupied && slot.session_id == session_id {
                return Some(i);
            }
        }

        // FNV-1a 64-bit hash
        let mut hash: u64 = 1469598103934665603;
        for b in session_id.bytes() {
            hash ^= b as u64;
            hash = hash.wrapping_mul(1099511628211);
        }
        let first = (hash % slots.len() as u64) as usize;

        // Linear probing for free slot
        for offset in 0..slots.len() {
            let index = (first + offset) % slots.len();
            if !slots[index].occupied {
                return Some(index);
            }
        }

        None // All slots occupied
    }

    /// Get messages for a slot.
    pub fn messages(&self, id_slot: usize) -> Vec<serde_json::Value> {
        let slots = match self.slots.lock() {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        if id_slot >= slots.len() {
            return Vec::new();
        }
        slots[id_slot].messages.clone()
    }

    /// Set messages for a slot, marking it occupied and bound to `session_id`.
    pub fn set_messages(
        &self,
        id_slot: usize,
        messages: Vec<serde_json::Value>,
        prompt_tokens: usize,
        session_id: &str,
    ) {
        let mut slots = match self.slots.lock() {
            Ok(s) => s,
            Err(_) => return,
        };
        if id_slot >= slots.len() {
            return;
        }
        let slot = &mut slots[id_slot];
        slot.messages = messages;
        if !session_id.is_empty() {
            slot.session_id = session_id.to_string();
        }
        slot.occupied = true;
        slot.prompt_tokens = prompt_tokens;
        slot.updated_at = now_secs();
    }

    /// Set processing state for a slot.
    pub fn set_processing(&self, id_slot: usize, processing: bool) {
        let mut slots = match self.slots.lock() {
            Ok(s) => s,
            Err(_) => return,
        };
        if id_slot >= slots.len() {
            return;
        }
        let slot = &mut slots[id_slot];
        slot.processing = processing;
        slot.state = if processing { "generating" } else { "idle" }.to_string();
        slot.updated_at = now_secs();
    }

    /// Reset a slot to free state.
    pub fn reset(&self, id_slot: usize) {
        let mut slots = match self.slots.lock() {
            Ok(s) => s,
            Err(_) => return,
        };
        if id_slot >= slots.len() {
            return;
        }
        let slot = &mut slots[id_slot];
        *slot = Slot::default();
    }

    /// Get a snapshot of a slot's status.
    #[allow(dead_code)]
    pub fn snapshot(&self, id_slot: usize) -> SessionSnapshot {
        let slots = match self.slots.lock() {
            Ok(s) => s,
            Err(_) => {
                return SessionSnapshot {
                    id_slot,
                    state: "invalid".to_string(),
                    is_processing: false,
                    session_bound: false,
                    prompt_tokens: 0,
                    updated_at: 0,
                }
            }
        };
        if id_slot >= slots.len() {
            return SessionSnapshot {
                id_slot,
                state: "invalid".to_string(),
                is_processing: false,
                session_bound: false,
                prompt_tokens: 0,
                updated_at: 0,
            };
        }
        let slot = &slots[id_slot];
        SessionSnapshot {
            id_slot,
            state: slot.state.clone(),
            is_processing: slot.processing,
            session_bound: slot.occupied,
            prompt_tokens: slot.prompt_tokens,
            updated_at: slot.updated_at,
        }
    }

    /// Get snapshots of all slots.
    pub fn snapshots(&self) -> Vec<SessionSnapshot> {
        let slots = match self.slots.lock() {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        slots
            .iter()
            .enumerate()
            .map(|(i, slot)| SessionSnapshot {
                id_slot: i,
                state: slot.state.clone(),
                is_processing: slot.processing,
                session_bound: slot.occupied,
                prompt_tokens: slot.prompt_tokens,
                updated_at: slot.updated_at,
            })
            .collect()
    }

    /// Get status JSON for all slots (for `/slots` endpoint).
    #[allow(dead_code)]
    pub fn status_json(&self) -> Vec<serde_json::Value> {
        let slots = match self.slots.lock() {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        slots
            .iter()
            .enumerate()
            .map(|(i, slot)| {
                serde_json::json!({
                    "id_slot": i,
                    "state": slot.state,
                    "is_processing": slot.processing,
                    "session_bound": slot.occupied,
                    "prompt_tokens": slot.prompt_tokens,
                    "updated_at": slot.updated_at,
                })
            })
            .collect()
    }
}

impl Default for SessionManager {
    fn default() -> Self {
        Self::new(1)
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_slot_assignment_consistency() {
        let sm = SessionManager::new(4);
        let slot1 = sm.resolve_slot("session-a").unwrap();
        let slot2 = sm.resolve_slot("session-a").unwrap();
        assert_eq!(slot1, slot2, "same session_id should map to same slot");
    }

    #[test]
    fn test_slot_linear_probing() {
        let sm = SessionManager::new(1);
        let s1 = sm.resolve_slot("a").unwrap();
        assert_eq!(s1, 0);
        // Bind it
        sm.set_messages(0, vec![], 0, "a");
        // Different session should fail (no free slots)
        assert!(sm.resolve_slot("b").is_none());
    }

    #[test]
    fn test_set_and_get_messages() {
        let sm = SessionManager::new(4);
        sm.set_messages(0, vec![serde_json::json!({"role": "user"})], 5, "s1");
        let msgs = sm.messages(0);
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0]["role"], "user");
    }

    #[test]
    fn test_reset_clears_slot() {
        let sm = SessionManager::new(4);
        sm.set_messages(0, vec![serde_json::json!({"role": "user"})], 5, "s1");
        sm.reset(0);
        assert!(!sm.snapshot(0).session_bound);
        assert_eq!(sm.snapshot(0).state, "idle");
        assert_eq!(sm.messages(0).len(), 0);
    }

    #[test]
    fn test_processing_state() {
        let sm = SessionManager::new(4);
        sm.set_processing(0, true);
        assert!(sm.snapshot(0).is_processing);
        assert_eq!(sm.snapshot(0).state, "generating");
        sm.set_processing(0, false);
        assert!(!sm.snapshot(0).is_processing);
        assert_eq!(sm.snapshot(0).state, "idle");
    }
}
