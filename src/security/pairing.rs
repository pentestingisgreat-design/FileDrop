//! Short-lived pairing codes and bearer tokens.
//!
//! A receiver displays a six-character code derived from a cryptographically
//! secure RNG. The code is only valid for a short window and is rate limited on
//! the server side. Exchanging a valid code yields a random bearer token which
//! is scoped to one sender device and expires independently.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use rand::Rng;

const CODE_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const CODE_LEN: usize = 6;
const DEFAULT_TOKEN_TTL: Duration = Duration::from_secs(3600);

#[derive(Debug, Clone)]
struct TokenRecord {
    device_id: String,
    expires: Instant,
}

#[derive(Debug)]
pub struct PairingManager {
    code: String,
    issued: Instant,
    code_ttl: Duration,
    token_ttl: Duration,
    tokens: HashMap<String, TokenRecord>,
}

impl PairingManager {
    pub fn new(code_ttl: Duration) -> Self {
        Self::with_token_ttl(code_ttl, DEFAULT_TOKEN_TTL)
    }

    pub fn with_token_ttl(code_ttl: Duration, token_ttl: Duration) -> Self {
        Self {
            code: generate_code(),
            issued: Instant::now(),
            code_ttl,
            token_ttl,
            tokens: HashMap::new(),
        }
    }

    /// Current code, rotating it if the previous one expired.
    pub fn current_code(&mut self) -> String {
        self.rotate_if_expired();
        self.code.clone()
    }

    /// Seconds until the displayed code expires.
    pub fn code_remaining_secs(&mut self) -> u64 {
        self.rotate_if_expired();
        self.code_ttl
            .saturating_sub(self.issued.elapsed())
            .as_secs()
    }

    pub fn force_rotate(&mut self) {
        self.code = generate_code();
        self.issued = Instant::now();
    }

    fn rotate_if_expired(&mut self) {
        if self.issued.elapsed() >= self.code_ttl {
            self.force_rotate();
        }
    }

    /// Check a user supplied code. Comparison is constant time with respect to
    /// the code contents. Expired codes are never accepted.
    pub fn verify(&mut self, guess: &str) -> bool {
        self.rotate_if_expired();
        if self.issued.elapsed() >= self.code_ttl {
            return false;
        }
        let normalized: String = guess
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_uppercase())
            .collect();
        if normalized.len() != CODE_LEN {
            return false;
        }
        constant_time_eq(normalized.as_bytes(), self.code.as_bytes())
    }

    /// Issue a token for a device that successfully paired.
    pub fn issue_token(&mut self, device_id: &str) -> String {
        self.cleanup();
        let token = random_token();
        self.tokens.insert(
            token.clone(),
            TokenRecord {
                device_id: device_id.to_string(),
                expires: Instant::now() + self.token_ttl,
            },
        );
        token
    }

    /// Validate a bearer token and return the device it belongs to.
    pub fn validate_token(&self, token: &str) -> Option<String> {
        let record = self.tokens.get(token)?;
        if record.expires <= Instant::now() {
            return None;
        }
        Some(record.device_id.clone())
    }

    fn cleanup(&mut self) {
        let now = Instant::now();
        self.tokens.retain(|_, record| record.expires > now);
    }

    #[cfg(test)]
    pub fn token_count(&self) -> usize {
        self.tokens.len()
    }
}

fn random_token() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill(&mut bytes);
    hex::encode(bytes)
}

fn generate_code() -> String {
    let mut rng = rand::thread_rng();
    (0..CODE_LEN)
        .map(|_| CODE_ALPHABET[rng.gen_range(0..CODE_ALPHABET.len())] as char)
        .collect()
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn correct_code_is_accepted() {
        let mut manager = PairingManager::new(Duration::from_secs(60));
        let code = manager.current_code();
        assert!(manager.verify(&code));
    }

    #[test]
    fn code_accepts_hyphens_and_lowercase() {
        let mut manager = PairingManager::new(Duration::from_secs(60));
        let code = manager.current_code();
        let typed = format!(
            "{}-{}",
            code[..3].to_ascii_lowercase(),
            code[3..].to_ascii_lowercase()
        );
        assert!(manager.verify(&typed));
    }

    #[test]
    fn wrong_code_is_rejected() {
        let mut manager = PairingManager::new(Duration::from_secs(60));
        let code = manager.current_code();
        let wrong = if code.starts_with('A') {
            "BBBBBB"
        } else {
            "AAAAAA"
        };
        assert!(!manager.verify(wrong));
        assert!(!manager.verify(""));
        assert!(!manager.verify("TOO-LONG-CODE"));
    }

    #[test]
    fn expired_code_is_rejected_and_rotated() {
        let mut manager = PairingManager::new(Duration::from_millis(30));
        let old = manager.current_code();
        std::thread::sleep(Duration::from_millis(60));
        assert!(!manager.verify(&old));
        let new_code = manager.current_code();
        assert!(manager.verify(&new_code));
    }

    #[test]
    fn tokens_validate_and_expire() {
        let mut manager =
            PairingManager::with_token_ttl(Duration::from_secs(60), Duration::from_millis(30));
        let token = manager.issue_token("device-a");
        assert_eq!(manager.validate_token(&token).as_deref(), Some("device-a"));
        std::thread::sleep(Duration::from_millis(60));
        assert!(manager.validate_token(&token).is_none());
    }

    #[test]
    fn unknown_token_is_rejected() {
        let manager = PairingManager::new(Duration::from_secs(60));
        assert!(manager.validate_token("deadbeef").is_none());
    }

    #[test]
    fn force_rotate_changes_code() {
        let mut manager = PairingManager::new(Duration::from_secs(600));
        let first = manager.current_code();
        manager.force_rotate();
        let second = manager.current_code();
        // A collision is possible but astronomically unlikely (32^6).
        assert_ne!(first, second);
        assert!(manager.verify(&second));
    }
}
