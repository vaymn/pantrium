//! Login throttling: exponential back-off after repeated failures, per client IP and per
//! user name, plus a cap on concurrent password checks (each Argon2 check costs ~19 MiB).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tokio::sync::Semaphore;

/// Failures allowed per client IP before back-off starts.
const IP_FREE_FAILURES: u32 = 5;
/// Higher for a user name, so one attacker cannot easily lock the real user out.
const USER_FREE_FAILURES: u32 = 20;
const MAX_DELAY: Duration = Duration::from_secs(15 * 60);
/// Forget a key after this long without failures.
const FORGET_AFTER: Duration = Duration::from_secs(24 * 3600);

pub struct LoginLimiter {
    entries: Mutex<HashMap<String, Entry>>,
    /// Concurrent password verifications.
    pub checks: Semaphore,
}

struct Entry {
    failures: u32,
    blocked_until: Instant,
    last_failure: Instant,
}

impl Default for LoginLimiter {
    fn default() -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            checks: Semaphore::new(2),
        }
    }
}

fn keys(ip: &str, name: &str) -> [(String, u32); 2] {
    [
        (format!("ip:{ip}"), IP_FREE_FAILURES),
        (
            format!("user:{}", name.trim().to_lowercase()),
            USER_FREE_FAILURES,
        ),
    ]
}

impl LoginLimiter {
    /// `Err(wait)` while this IP or name is blocked.
    pub fn check(&self, ip: &str, name: &str) -> Result<(), Duration> {
        let now = Instant::now();
        let mut m = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        m.retain(|_, e| now.duration_since(e.last_failure) < FORGET_AFTER);
        let wait = keys(ip, name)
            .iter()
            .filter_map(|(k, _)| m.get(k))
            .map(|e| e.blocked_until.saturating_duration_since(now))
            .max()
            .unwrap_or_default();
        if wait.is_zero() {
            Ok(())
        } else {
            Err(wait)
        }
    }

    pub fn failure(&self, ip: &str, name: &str) {
        let now = Instant::now();
        let mut m = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        for (k, free) in keys(ip, name) {
            let e = m.entry(k).or_insert(Entry {
                failures: 0,
                blocked_until: now,
                last_failure: now,
            });
            e.failures += 1;
            e.last_failure = now;
            if e.failures > free {
                let exp = (e.failures - free - 1).min(10);
                e.blocked_until = now + Duration::from_secs(1 << exp).min(MAX_DELAY);
            }
        }
    }

    pub fn success(&self, ip: &str, name: &str) {
        let mut m = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        for (k, _) in keys(ip, name) {
            m.remove(&k);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backs_off_after_free_failures() {
        let l = LoginLimiter::default();
        for _ in 0..IP_FREE_FAILURES {
            assert!(l.check("1.2.3.4", "moi").is_ok());
            l.failure("1.2.3.4", "moi");
        }
        assert!(l.check("1.2.3.4", "moi").is_ok());
        l.failure("1.2.3.4", "moi");
        assert!(l.check("1.2.3.4", "moi").is_err());
        // Another IP is not blocked for the same name yet.
        assert!(l.check("5.6.7.8", "moi").is_ok());
        l.success("1.2.3.4", "moi");
        assert!(l.check("1.2.3.4", "moi").is_ok());
    }
}
