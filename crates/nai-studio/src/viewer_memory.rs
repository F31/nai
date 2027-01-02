use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, time::UNIX_EPOCH};

const RETENTION_MS: u64 = 30 * 24 * 60 * 60 * 1000;
const MAX_VIEWERS: usize = 256;

#[derive(Default, Deserialize, PartialEq, Serialize)]
#[serde(transparent)]
pub struct GiftMemory(BTreeMap<String, u64>);

pub fn wall_time_ms() -> Option<u64> {
    UNIX_EPOCH.elapsed().ok()?.as_millis().try_into().ok()
}

pub fn viewer_key(room: &str, uid: &str) -> String {
    Sha256::digest(format!("nai:viewer-gift:v1\0douyin\0{room}\0{uid}"))
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

impl GiftMemory {
    pub fn active(&self, key: &str, now: u64) -> bool {
        self.0.get(key).is_some_and(|at| valid_time(*at, now))
    }

    pub fn refresh(&mut self, facts: impl IntoIterator<Item = (String, u64)>, now: u64) {
        self.0.retain(|key, at| {
            key.len() == 64
                && key.bytes().all(|byte| byte.is_ascii_hexdigit())
                && valid_time(*at, now)
        });
        for (key, at) in facts {
            if valid_time(at, now) {
                let last = self.0.entry(key).or_default();
                *last = (*last).max(at);
            }
        }
        while self.0.len() > MAX_VIEWERS {
            let Some(key) = self
                .0
                .iter()
                .min_by_key(|(_, at)| *at)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            self.0.remove(&key);
        }
    }
}

fn valid_time(occurred: u64, now: u64) -> bool {
    occurred > 0
        && now
            .checked_sub(occurred)
            .is_some_and(|age| age < RETENTION_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cross_session_memory_expires_and_separates_rooms() {
        let mut memory = GiftMemory::default();
        let key = viewer_key("room1", "viewer");
        memory.refresh([(key.clone(), 100), (key.clone(), 50)], 100);
        let stored = serde_json::to_string(&memory).unwrap();
        let restored: GiftMemory = serde_json::from_str(&stored).unwrap();
        assert!(!stored.contains("room1") && !stored.contains("viewer"));
        assert!(restored.active(&key, 101));
        assert!(!restored.active(&viewer_key("room2", "viewer"), 101));
        assert!(!restored.active(&key, RETENTION_MS + 100));
    }
}
