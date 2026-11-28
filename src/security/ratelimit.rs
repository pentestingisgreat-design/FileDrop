//! Per-address authentication attempt limiting.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::time::{Duration, Instant};

#[derive(Debug)]
pub struct AttemptLimiter {
    max_attempts: u32,
    window: Duration,
    attempts: HashMap<IpAddr, VecDeque<Instant>>,
}

impl AttemptLimiter {
    pub fn new(max_attempts: u32, window: Duration) -> Self {
        Self {
            max_attempts: max_attempts.max(1),
            window,
            attempts: HashMap::new(),
        }
    }

    /// True when `ip` is still allowed to make an attempt.
    pub fn allow(&mut self, ip: IpAddr) -> bool {
        let now = Instant::now();
        let entry = self.attempts.entry(ip).or_default();
        while let Some(front) = entry.front() {
            if now.duration_since(*front) > self.window {
                entry.pop_front();
            } else {
                break;
            }
        }
        entry.len() < self.max_attempts as usize
    }

    /// Record a failed attempt.
    pub fn failure(&mut self, ip: IpAddr) {
        let now = Instant::now();
        let entry = self.attempts.entry(ip).or_default();
        while let Some(front) = entry.front() {
            if now.duration_since(*front) > self.window {
                entry.pop_front();
            } else {
                break;
            }
        }
        entry.push_back(now);
    }

    /// Clear failures after a successful pairing.
    pub fn success(&mut self, ip: IpAddr) {
        self.attempts.remove(&ip);
    }

    /// Remove all empty/expired buckets.
    pub fn cleanup(&mut self) {
        let now = Instant::now();
        let window = self.window;
        self.attempts.retain(|_, entry| {
            while let Some(front) = entry.front() {
                if now.duration_since(*front) > window {
                    entry.pop_front();
                } else {
                    break;
                }
            }
            !entry.is_empty()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_after_limit() {
        let mut limiter = AttemptLimiter::new(3, Duration::from_secs(60));
        let ip: IpAddr = "192.168.1.9".parse().unwrap();
        assert!(limiter.allow(ip));
        limiter.failure(ip);
        assert!(limiter.allow(ip));
        limiter.failure(ip);
        assert!(limiter.allow(ip));
        limiter.failure(ip);
        assert!(!limiter.allow(ip));
    }

    #[test]
    fn success_clears_attempts() {
        let mut limiter = AttemptLimiter::new(1, Duration::from_secs(60));
        let ip: IpAddr = "192.168.1.9".parse().unwrap();
        limiter.failure(ip);
        assert!(!limiter.allow(ip));
        limiter.success(ip);
        assert!(limiter.allow(ip));
    }

    #[test]
    fn window_expiry_unblocks() {
        let mut limiter = AttemptLimiter::new(1, Duration::from_millis(20));
        let ip: IpAddr = "192.168.1.9".parse().unwrap();
        limiter.failure(ip);
        assert!(!limiter.allow(ip));
        std::thread::sleep(Duration::from_millis(40));
        assert!(limiter.allow(ip));
    }

    #[test]
    fn addresses_are_independent() {
        let mut limiter = AttemptLimiter::new(1, Duration::from_secs(60));
        let a: IpAddr = "192.168.1.9".parse().unwrap();
        let b: IpAddr = "192.168.1.10".parse().unwrap();
        limiter.failure(a);
        assert!(!limiter.allow(a));
        assert!(limiter.allow(b));
    }
}
