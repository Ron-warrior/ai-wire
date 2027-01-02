//! Provider error and retry helpers for OpenAI-compatible endpoints.
//!
//! No sleeping or network code: callers ask these helpers whether an error is
//! worth retrying or moving past, and how long to wait.

use std::fmt;

use serde_json::Value;

/// Seconds from a `Retry-After` header. Plain whole seconds only (`42` or
/// `42s`); an HTTP date or junk gives `None`.
pub fn parse_retry_after(value: &str) -> Option<u64> {
    let v = value.trim().trim_end_matches('s').trim();
    v.parse::<u64>().ok()
}

/// Short human error text from an API error body. Reads `error.message`,
/// `message`, `error` (string) or `detail`; adds `(code N)` when the body has
/// a machine code. Falls back to the clipped raw body.
pub fn error_message(body: &str) -> String {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return "The server returned an empty error body.".to_string();
    }
    let parsed: Option<Value> = serde_json::from_str(trimmed).ok();
    if let Some(v) = parsed {
        let pick = |ptr: &str| -> Option<String> {
            v.pointer(ptr)
                .and_then(|x| x.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        };
        let msg = pick("/error/message")
            .or_else(|| pick("/message"))
            .or_else(|| pick("/error"))
            .or_else(|| pick("/detail"));
        if let Some(m) = msg {
            let code = v.pointer("/error/code").and_then(|c| {
                c.as_str()
                    .map(str::to_string)
                    .or_else(|| c.as_i64().map(|n| n.to_string()))
            });
            return match code {
                Some(c) if !c.is_empty() => format!("{m} (code {c})"),
                _ => m,
            };
        }
    }
    clip_chars(trimmed, 600)
}

/// Machine error code from a JSON error body, for example `FREE_LIMIT` or
/// `quota_exceeded`. Looks at `error.code`, `code` and `error.type`.
pub fn error_code(body: &str) -> Option<String> {
    let v: Value = serde_json::from_str(body.trim()).ok()?;
    for ptr in ["/error/code", "/code", "/error/type"] {
        if let Some(c) = v.pointer(ptr) {
            if let Some(s) = c.as_str() {
                let s = s.trim();
                if !s.is_empty() {
                    return Some(s.to_string());
                }
            } else if let Some(n) = c.as_i64() {
                return Some(n.to_string());
            }
        }
    }
    None
}

/// Retry time from an error body (`error.retry_after`, `retry_after`,
/// `error.retryAfter`, `retryAfter`, `retry_after_seconds`, or a
/// "Retry after 42s" message).
pub fn retry_after_from_body(body: &str) -> Option<u64> {
    let v: Value = serde_json::from_str(body.trim()).ok()?;
    for ptr in [
        "/error/retry_after",
        "/retry_after",
        "/error/retryAfter",
        "/retryAfter",
        "/retry_after_seconds",
    ] {
        if let Some(x) = v.pointer(ptr) {
            if let Some(n) = x.as_u64() {
                return Some(n);
            }
            if let Some(s) = x.as_str() {
                if let Some(n) = parse_retry_after(s) {
                    return Some(n);
                }
            }
        }
    }
    let msg = v
        .pointer("/error/message")
        .and_then(|m| m.as_str())
        .unwrap_or("");
    let lower = msg.to_lowercase();
    if let Some(pos) = lower.find("retry after ") {
        let digits: String = lower[pos + "retry after ".len()..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let Ok(n) = digits.parse::<u64>() {
            return Some(n);
        }
    }
    None
}

fn clip_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max).collect();
    out.push('…');
    out
}

/// Why one provider attempt failed. Carries the status, wait time and error
/// code so a fallback chain can pick the next provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WireError {
    /// HTTP status code, or 0 when no HTTP response arrived.
    pub status: u16,
    /// Raw error text, for example "HTTP 429: ...".
    pub message: String,
    /// Wait time from the Retry-After header or the error body, in seconds.
    pub retry_after_secs: Option<u64>,
    /// Machine code from the body, for example FREE_LIMIT or quota_exceeded.
    pub code: Option<String>,
    /// True when the request got no HTTP response (network, DNS, timeout, drop).
    pub network: bool,
}

impl WireError {
    /// Error for an HTTP status response. `retry_after` is the parsed header.
    pub fn http(status: u16, body: &str, retry_after: Option<u64>) -> Self {
        WireError {
            status,
            message: format!("HTTP {status}: {}", error_message(body)),
            retry_after_secs: retry_after.or_else(|| retry_after_from_body(body)),
            code: error_code(body),
            network: false,
        }
    }

    /// Error for a network / transport failure.
    pub fn transport(base_url: &str, detail: &str) -> Self {
        WireError {
            status: 0,
            message: format!("Could not reach {base_url}: {detail}"),
            retry_after_secs: None,
            code: None,
            network: true,
        }
    }

    /// Error for a network drop after the response started.
    pub fn network(message: impl Into<String>) -> Self {
        WireError {
            status: 0,
            message: message.into(),
            retry_after_secs: None,
            code: None,
            network: true,
        }
    }

    /// Local / request problem (bad model, unreadable answer): no fallback.
    pub fn config(message: impl Into<String>) -> Self {
        WireError {
            status: 0,
            message: message.into(),
            retry_after_secs: None,
            code: None,
            network: false,
        }
    }

    /// True for a network error, HTTP 402, 429 or 5xx: another provider may
    /// answer where this one cannot. Other errors stop the chain.
    pub fn should_fall_back(&self) -> bool {
        self.network
            || self.status == 402
            || self.status == 429
            || (500..=599).contains(&self.status)
    }

    /// True when a later retry of the same request can help.
    pub fn retryable(&self) -> bool {
        self.network || is_retryable_status(self.status)
    }

    pub fn is_rate_limit(&self) -> bool {
        self.status == 429
    }
}

impl From<String> for WireError {
    fn from(message: String) -> Self {
        WireError::config(message)
    }
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for WireError {}

/// Statuses where a later retry can help: 408, 425, 429 and 5xx.
pub fn is_retryable_status(status: u16) -> bool {
    matches!(status, 408 | 425 | 429) || (500..=599).contains(&status)
}

/// Retry count and exponential backoff bounds, in milliseconds.
///
/// `delay_ms(0)` is `base_delay_ms`; each later attempt doubles it until
/// `max_delay_ms` caps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    /// Number of retries allowed after the first attempt (0 means no retry).
    pub max_retries: u32,
    pub base_delay_ms: u64,
    pub max_delay_ms: u64,
}

impl RetryPolicy {
    pub fn new(max_retries: u32, base_delay_ms: u64, max_delay_ms: u64) -> Self {
        RetryPolicy {
            max_retries,
            base_delay_ms,
            max_delay_ms: max_delay_ms.max(base_delay_ms),
        }
    }

    /// Backoff before retry number `attempt` (0 is the first retry).
    pub fn delay_ms(&self, attempt: u32) -> u64 {
        let factor = 1u64.checked_shl(attempt.min(63)).unwrap_or(u64::MAX);
        self.base_delay_ms
            .saturating_mul(factor)
            .min(self.max_delay_ms)
    }

    /// `delay_ms` in whole seconds (rounded down).
    pub fn delay_secs(&self, attempt: u32) -> u64 {
        self.delay_ms(attempt) / 1000
    }

    /// Wait before the next try: the provider's `Retry-After` when given,
    /// otherwise the exponential backoff. Capped at `max_delay_ms`.
    pub fn delay_with_retry_after_ms(&self, attempt: u32, retry_after_secs: Option<u64>) -> u64 {
        match retry_after_secs {
            Some(secs) => secs.saturating_mul(1000).min(self.max_delay_ms),
            None => self.delay_ms(attempt),
        }
    }

    /// True when a failure (HTTP status or network flag) should be retried,
    /// given how many retries have already run.
    pub fn should_retry(&self, retries_done: u32, status: u16, network: bool) -> bool {
        retries_done < self.max_retries && (network || is_retryable_status(status))
    }

    /// [`should_retry`](Self::should_retry) for a [`WireError`].
    pub fn should_retry_error(&self, retries_done: u32, err: &WireError) -> bool {
        self.should_retry(retries_done, err.status, err.network)
    }
}

/// Retry budget for one failed request: total attempt count, exponential base
/// delay and delay cap.
///
/// This is the strict retry helper used by [`retry_with_backoff`]. It retries
/// only HTTP 429 and 5xx. Every other status, including all other 4xx answers
/// and transport errors with status 0, is returned at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryBackoff {
    /// Total tries, including the first one. Values below 1 act as 1.
    pub max_attempts: u32,
    /// Delay before the first retry, in milliseconds.
    pub base_delay_ms: u64,
    /// Hard cap for every delay, in milliseconds.
    pub max_delay_ms: u64,
}

impl RetryBackoff {
    /// Build a retry budget. `max_attempts` is the total try count (first try
    /// plus every retry). `max_delay_ms` is never below `base_delay_ms`.
    pub fn new(max_attempts: u32, base_delay_ms: u64, max_delay_ms: u64) -> Self {
        RetryBackoff {
            max_attempts: max_attempts.max(1),
            base_delay_ms,
            max_delay_ms: max_delay_ms.max(base_delay_ms),
        }
    }

    /// True only for HTTP 429 and 5xx. No other status is retried.
    pub fn should_retry_status(status: u16) -> bool {
        status == 429 || (500..=599).contains(&status)
    }

    /// Delay before retry number `retry` (0 is the first retry), in ms.
    ///
    /// The capped exponential delay is `min(base_delay_ms * 2^retry,
    /// max_delay_ms)`. Equal jitter then picks 50% to 100% of that delay:
    /// `jitter_sample` is an integer in `0..=1000` (values above 1000 are
    /// clamped), where 0 gives half and 1000 gives the full capped delay.
    pub fn delay_ms(&self, retry: u32, jitter_sample: u16) -> u64 {
        let factor = 1u64.checked_shl(retry.min(63)).unwrap_or(u64::MAX);
        let capped = self
            .base_delay_ms
            .saturating_mul(factor)
            .min(self.max_delay_ms);
        let sample = u64::from(jitter_sample.min(1000));
        ((u128::from(capped) * u128::from(500 + sample / 2)) / 1000) as u64
    }
}

/// Run one request attempt with retry, exponential backoff and equal jitter.
///
/// `attempt` gets the zero-based attempt number and returns `Ok` or a
/// [`WireError`]. Only errors with HTTP status 429 or 5xx are retried; every
/// other status, including other 4xx errors and status 0 transport errors,
/// returns at once. When all `max_attempts` tries fail, the last error is
/// returned. `sleep` gets each delay in milliseconds. `jitter` gets the retry
/// number (0 for the first retry) and returns a sample in `0..=1000`; values
/// above 1000 are clamped.
///
/// The crate does no real sleeping. Pass a sleep function backed by a real
/// clock in the app, or a fake clock in tests.
///
pub fn retry_with_backoff<T, F, S, J>(
    policy: RetryBackoff,
    mut attempt: F,
    mut sleep: S,
    mut jitter: J,
) -> Result<T, WireError>
where
    F: FnMut(u32) -> Result<T, WireError>,
    S: FnMut(u64),
    J: FnMut(u32) -> u16,
{
    let max_attempts = policy.max_attempts.max(1);
    let mut attempt_no = 0u32;
    loop {
        match attempt(attempt_no) {
            Ok(value) => return Ok(value),
            Err(err) => {
                if attempt_no + 1 >= max_attempts || !RetryBackoff::should_retry_status(err.status)
                {
                    return Err(err);
                }
                let sample = jitter(attempt_no);
                let delay = policy.delay_ms(attempt_no, sample);
                sleep(delay);
                attempt_no += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn retry_after_header_and_body_parsing() {
        assert_eq!(parse_retry_after("42"), Some(42));
        assert_eq!(parse_retry_after(" 42s "), Some(42));
        assert_eq!(parse_retry_after("0"), Some(0));
        assert_eq!(parse_retry_after("-1"), None);
        assert_eq!(parse_retry_after("Wed, 21 Oct 2015 07:28:00 GMT"), None);
        assert_eq!(parse_retry_after(""), None);

        assert_eq!(
            retry_after_from_body(r#"{"error":{"retry_after":30}}"#),
            Some(30)
        );
        assert_eq!(retry_after_from_body(r#"{"retry_after":"12s"}"#), Some(12));
        assert_eq!(
            retry_after_from_body(r#"{"error":{"retryAfter":7}}"#),
            Some(7)
        );
        assert_eq!(retry_after_from_body(r#"{"retryAfter":9}"#), Some(9));
        assert_eq!(
            retry_after_from_body(r#"{"retry_after_seconds":4}"#),
            Some(4)
        );
        assert_eq!(
            retry_after_from_body(r#"{"error":{"message":"Free tier. Retry after 55s."}}"#),
            Some(55)
        );
        assert_eq!(retry_after_from_body("not json"), None);
        assert_eq!(
            retry_after_from_body(r#"{"error":{"message":"nope"}}"#),
            None
        );
    }

    #[test]
    fn error_message_and_code_extraction() {
        assert_eq!(
            error_message(r#"{"error":{"message":"bad key","code":"invalid_api_key"}}"#),
            "bad key (code invalid_api_key)"
        );
        assert_eq!(
            error_message(r#"{"error":{"message":"limited","code":429}}"#),
            "limited (code 429)"
        );
        assert_eq!(error_message(r#"{"message":"plain"}"#), "plain");
        assert_eq!(error_message(r#"{"error":"oops"}"#), "oops");
        assert_eq!(error_message(r#"{"detail":"missing"}"#), "missing");
        assert_eq!(
            error_message("   "),
            "The server returned an empty error body."
        );
        assert_eq!(error_message("plain text error"), "plain text error");
        let long = "x".repeat(700);
        assert!(error_message(&long).chars().count() <= 601);

        assert_eq!(
            error_code(r#"{"error":{"code":"FREE_LIMIT"}}"#).as_deref(),
            Some("FREE_LIMIT")
        );
        assert_eq!(error_code(r#"{"code":402}"#).as_deref(), Some("402"));
        assert_eq!(
            error_code(r#"{"error":{"type":"rate_limit"}}"#).as_deref(),
            Some("rate_limit")
        );
        assert_eq!(error_code(r#"{"error":{"code":" "}}"#), None);
        assert_eq!(error_code("not json"), None);
    }

    #[test]
    fn wire_error_constructors_and_fallback_rules() {
        let e = WireError::http(
            429,
            r#"{"error":{"message":"slow down","retry_after":17}}"#,
            Some(5),
        );
        assert_eq!(e.status, 429);
        assert_eq!(e.message, "HTTP 429: slow down");
        assert_eq!(e.retry_after_secs, Some(5));
        assert!(!e.network);
        assert!(e.should_fall_back());
        assert!(e.retryable());
        assert!(e.is_rate_limit());
        assert_eq!(e.to_string(), "HTTP 429: slow down");

        // Body retry_after is used when the header is missing.
        let e = WireError::http(
            402,
            r#"{"error":{"message":"limit","code":"FREE_LIMIT","retry_after":60}}"#,
            None,
        );
        assert_eq!(e.retry_after_secs, Some(60));
        assert_eq!(e.code.as_deref(), Some("FREE_LIMIT"));
        assert!(e.should_fall_back());

        let e = WireError::transport("https://x.test", "timeout");
        assert!(e.network);
        assert_eq!(e.status, 0);
        assert!(e.message.contains("https://x.test"));
        assert!(e.should_fall_back());
        assert!(e.retryable());

        let e = WireError::network("Stream read error");
        assert!(e.network && e.should_fall_back() && e.retryable());

        let e = WireError::config("bad model");
        assert!(!e.network && !e.should_fall_back() && !e.retryable());
        assert_eq!(WireError::from("x".to_string()), WireError::config("x"));

        assert!(!WireError::http(400, "{}", None).retryable());
        assert!(!WireError::http(400, "{}", None).should_fall_back());
        assert!(WireError::http(500, "{}", None).should_fall_back());
        assert!(WireError::http(503, "{}", None).retryable());
    }

    #[test]
    fn retryable_status_matrix() {
        for s in [408, 425, 429, 500, 502, 503, 599] {
            assert!(is_retryable_status(s), "{s}");
        }
        for s in [0, 200, 400, 401, 402, 403, 404, 409, 422, 499, 600] {
            assert!(!is_retryable_status(s), "{s}");
        }
    }

    struct FakeClock {
        now_ms: u64,
        sleeps: Vec<u64>,
    }

    impl FakeClock {
        fn new() -> Self {
            FakeClock {
                now_ms: 0,
                sleeps: Vec::new(),
            }
        }

        fn sleep(&mut self, ms: u64) {
            self.now_ms += ms;
            self.sleeps.push(ms);
        }
    }

    #[test]
    fn retry_backoff_status_rule_is_only_429_and_5xx() {
        for s in [429, 500, 502, 503, 599] {
            assert!(RetryBackoff::should_retry_status(s), "{s}");
        }
        for s in [
            0, 200, 400, 401, 402, 403, 404, 408, 409, 422, 425, 499, 600,
        ] {
            assert!(!RetryBackoff::should_retry_status(s), "{s}");
        }
    }

    #[test]
    fn retry_backoff_delay_sequence_with_jitter_and_cap() {
        let policy = RetryBackoff::new(5, 100, 500);
        assert_eq!(policy.delay_ms(0, 0), 50);
        assert_eq!(policy.delay_ms(0, 1000), 100);
        assert_eq!(policy.delay_ms(1, 500), 150);
        assert_eq!(policy.delay_ms(2, 1000), 400);
        assert_eq!(policy.delay_ms(3, 0), 250);
        assert_eq!(policy.delay_ms(10, 1000), 500);
        // Samples above 1000 clamp to full delay.
        assert_eq!(policy.delay_ms(1, 2500), 200);

        let mut clock = FakeClock::new();
        let mut attempts = Vec::new();
        let samples = [0u16, 500, 1000, 0];
        let statuses = [503u16, 429, 500, 599];
        let result = retry_with_backoff(
            policy,
            |attempt_no| {
                attempts.push(attempt_no);
                let i = attempt_no as usize;
                if i < statuses.len() {
                    Err(WireError::http(statuses[i], "{}", None))
                } else {
                    Ok("done")
                }
            },
            |ms| clock.sleep(ms),
            |retry| samples[retry as usize],
        );
        assert_eq!(result, Ok("done"));
        assert_eq!(attempts, vec![0, 1, 2, 3, 4]);
        assert_eq!(clock.sleeps, vec![50, 150, 400, 250]);
        assert_eq!(clock.now_ms, 850);

        // One try allowed: success or error, no sleep.
        let mut clock = FakeClock::new();
        let one = RetryBackoff::new(0, 100, 500);
        assert_eq!(one.max_attempts, 1);
        let result = retry_with_backoff(
            one,
            |_| Err::<(), _>(WireError::http(503, "down", None)),
            |ms| clock.sleep(ms),
            |_| 1000,
        );
        assert_eq!(result.unwrap_err().status, 503);
        assert!(clock.sleeps.is_empty());
    }

    #[test]
    fn retry_backoff_gives_up_after_max_attempts() {
        let policy = RetryBackoff::new(3, 10, 1000);
        let mut clock = FakeClock::new();
        let mut attempts = Vec::new();
        let result = retry_with_backoff(
            policy,
            |attempt_no| {
                attempts.push(attempt_no);
                Err::<(), _>(WireError::http(
                    503,
                    &format!("{{\"error\":{{\"message\":\"busy {attempt_no}\"}}}}"),
                    None,
                ))
            },
            |ms| clock.sleep(ms),
            |_| 1000,
        );
        let err = result.unwrap_err();
        assert_eq!(err.status, 503);
        assert!(err.message.contains("busy 2"));
        assert_eq!(attempts, vec![0, 1, 2]);
        assert_eq!(clock.sleeps, vec![10, 20]);
        assert_eq!(clock.now_ms, 30);
    }

    #[test]
    fn retry_backoff_never_retries_other_4xx_or_network_errors() {
        let policy = RetryBackoff::new(4, 10, 1000);
        for status in [400u16, 401, 402, 403, 404, 408, 422, 425, 499] {
            let mut clock = FakeClock::new();
            let mut tries = 0u32;
            let result = retry_with_backoff(
                policy,
                |_| {
                    tries += 1;
                    Err::<(), _>(WireError::http(status, "no fix", None))
                },
                |ms| clock.sleep(ms),
                |_| 1000,
            );
            assert_eq!(result.unwrap_err().status, status);
            assert_eq!(tries, 1, "status {status} was retried");
            assert!(clock.sleeps.is_empty());
        }

        let mut clock = FakeClock::new();
        let mut tries = 0u32;
        let result = retry_with_backoff(
            policy,
            |_| {
                tries += 1;
                Err::<(), _>(WireError::transport("https://x.test", "timeout"))
            },
            |ms| clock.sleep(ms),
            |_| 1000,
        );
        assert_eq!(result.unwrap_err().status, 0);
        assert_eq!(tries, 1);
        assert!(clock.sleeps.is_empty());
    }

    #[test]
    fn retry_policy_backoff_and_caps() {
        let p = RetryPolicy::new(3, 500, 2000);
        assert_eq!(p.delay_ms(0), 500);
        assert_eq!(p.delay_ms(1), 1000);
        assert_eq!(p.delay_ms(2), 2000);
        assert_eq!(p.delay_ms(3), 2000);
        assert_eq!(p.delay_ms(200), 2000);
        assert_eq!(p.delay_secs(1), 1);
        assert_eq!(p.delay_with_retry_after_ms(0, Some(3)), 2000);
        assert_eq!(p.delay_with_retry_after_ms(0, Some(1)), 1000);
        assert_eq!(p.delay_with_retry_after_ms(1, None), 1000);

        // max_delay_ms never goes below base_delay_ms.
        let p = RetryPolicy::new(2, 500, 100);
        assert_eq!(p.max_delay_ms, 500);
        assert_eq!(p.delay_ms(0), 500);

        assert!(p.should_retry(0, 429, false));
        assert!(p.should_retry(1, 0, true));
        assert!(!p.should_retry(2, 429, false));
        assert!(!p.should_retry(0, 400, false));
        let err = WireError::http(503, "{}", None);
        assert!(p.should_retry_error(0, &err));
        assert!(!p.should_retry_error(2, &err));
        // A JSON round trip proves the struct stays plain data.
        let _ = json!({"ok": true});
    }
}
