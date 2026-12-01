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

/// Signup attempts allowed per client IP and window: each one may create an account, and
/// says whether an address is taken.
const SIGNUP_PER_WINDOW: usize = 5;
const SIGNUP_WINDOW: Duration = Duration::from_secs(3600);

/// Signup throttling: at most `SIGNUP_PER_WINDOW` attempts per client IP in any hour, whatever
/// their outcome.
#[derive(Default)]
pub struct SignupLimiter {
    attempts: Mutex<HashMap<String, Vec<Instant>>>,
}

impl SignupLimiter {
    /// Records an attempt, or `Err(wait)` when this IP has used its attempts.
    pub fn attempt(&self, ip: &str) -> Result<(), Duration> {
        self.attempt_at(ip, Instant::now())
    }

    fn attempt_at(&self, ip: &str, now: Instant) -> Result<(), Duration> {
        let mut m = self.attempts.lock().unwrap_or_else(|e| e.into_inner());
        m.retain(|_, v| {
            v.retain(|t| now.duration_since(*t) < SIGNUP_WINDOW);
            !v.is_empty()
        });
        let v = m.entry(ip.to_string()).or_default();
        if v.len() >= SIGNUP_PER_WINDOW {
            return Err((v[0] + SIGNUP_WINDOW).saturating_duration_since(now));
        }
        v.push(now);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signup_attempts_per_ip_and_hour() {
        let l = SignupLimiter::default();
        let t0 = Instant::now();
        for _ in 0..SIGNUP_PER_WINDOW {
            assert!(l.attempt_at("1.1.1.1", t0).is_ok());
        }
        let wait = l.attempt_at("1.1.1.1", t0).unwrap_err();
        assert_eq!(wait, SIGNUP_WINDOW);
        // Another IP is not affected; the first one gets attempts back an hour later.
        assert!(l.attempt_at("2.2.2.2", t0).is_ok());
        assert!(l.attempt_at("1.1.1.1", t0 + SIGNUP_WINDOW).is_ok());
    }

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
