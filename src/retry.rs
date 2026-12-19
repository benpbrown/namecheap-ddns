//! Retry one DNS assignment at a time. Never replay earlier hosts in a batch.
use anyhow::{Result, anyhow, bail};
use std::io::ErrorKind;
use std::time::{Duration, SystemTime};
use url::Url;

const REQUEST_TIMEOUT_SECS: u64 = 10;
const MAX_BODY: u64 = 64 * 1024;
const MAX_SERVER_WAIT: Duration = Duration::from_secs(10);
const BACKOFF_MS: [u64; 2] = [1_000, 2_000];

struct Failure {
    message: String,
    // None means permanent. Zero means normal backoff without a server hint.
    retry_after: Option<Duration>,
}

impl Failure {
    fn transport(error: ureq::Error) -> Self {
        // Do not print errors from the HTTP client. They can include the secret URL.
        let transient = match &error {
            ureq::Error::HostNotFound | ureq::Error::Timeout(_) | ureq::Error::BodyStalled => true,
            // Rust can report transient resolver errors as Uncategorized (Unix)
            // or a raw socket error (Windows). Bound those retries too, but
            // never retry invalid TLS data, configuration or permission errors.
            ureq::Error::Io(e) => !matches!(
                e.kind(),
                ErrorKind::InvalidInput
                    | ErrorKind::InvalidData
                    | ErrorKind::PermissionDenied
                    | ErrorKind::Unsupported
                    | ErrorKind::Other
            ),
            _ => false,
        };
        let message = match error {
            ureq::Error::Io(e) => format!("Network error ({})", e.kind()),
            ureq::Error::HostNotFound => "Address not found".into(),
            ureq::Error::Timeout(_) => "Request timed out".into(),
            ureq::Error::BodyStalled => "Response stalled".into(),
            ureq::Error::BodyExceedsLimit(_) => "Response too large".into(),
            _ => "HTTP or TLS protocol error".into(),
        };
        Self {
            message,
            retry_after: transient.then_some(Duration::ZERO),
        }
    }

    fn status(code: u16, header: Option<&str>, now: SystemTime) -> Self {
        let mut message = format!("HTTP {code}");
        let retry_after = if matches!(code, 408 | 429 | 500 | 502 | 503 | 504) {
            let wait = header.map_or(Duration::ZERO, |value| parse_wait(value.trim(), now));
            if wait > MAX_SERVER_WAIT {
                message.push_str(" (Retry-After exceeds wait budget)");
                None
            } else {
                Some(wait)
            }
        } else {
            None
        };
        Self {
            message,
            retry_after,
        }
    }
}

fn parse_wait(value: &str, now: SystemTime) -> Duration {
    if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) {
        // An overflowing delta is a very long delay, not a malformed short one.
        return Duration::from_secs(value.parse().unwrap_or(u64::MAX));
    }
    httpdate::parse_http_date(value)
        .ok()
        .and_then(|date| date.duration_since(now).ok())
        .unwrap_or_default()
}

pub fn client() -> ureq::Agent {
    // The source address matters for DDNS. Do not route through ambient proxies.
    ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(REQUEST_TIMEOUT_SECS)))
        .build()
        .into()
}

fn request(client: &ureq::Agent, url: &Url) -> Result<Vec<u8>, Failure> {
    let mut response = client
        .get(url.as_str())
        .call()
        .map_err(Failure::transport)?;
    let status = response.status().as_u16();
    let header = |key: &str| response.headers().get(key).and_then(|v| v.to_str().ok());
    if status != 200 {
        return Err(Failure::status(
            status,
            header("retry-after"),
            SystemTime::now(),
        ));
    }

    let length = header("content-length").and_then(|s| s.trim().parse::<u64>().ok());
    if length.is_some_and(|n| n > MAX_BODY) {
        return Err(Failure::transport(ureq::Error::BodyExceedsLimit(MAX_BODY)));
    }
    response
        .body_mut()
        .with_config()
        .limit(MAX_BODY)
        .read_to_vec()
        .map_err(Failure::transport)
}

pub fn fetch(client: &ureq::Agent, url: &Url) -> Result<String> {
    let mut windows = BACKOFF_MS.into_iter();
    loop {
        match request(client, url) {
            Ok(bytes) => {
                return String::from_utf8(bytes).map_err(|_| anyhow!("Invalid response encoding"));
            }
            Err(failure) => {
                let (Some(minimum), Some(window)) = (failure.retry_after, windows.next()) else {
                    bail!("{}", failure.message);
                };
                // Full jitter after the server's minimum, so clients do not wake in lockstep.
                let delay = minimum + Duration::from_millis(fastrand::u64(0..=window));
                eprintln!("{}; retrying in {} ms", failure.message, delay.as_millis());
                std::thread::sleep(delay);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn honors_seconds_and_dates_without_overflow() {
        let now = SystemTime::UNIX_EPOCH;
        let wait = |s: &str| Failure::status(429, Some(s), now).retry_after;
        assert_eq!(wait(" 5 "), Some(Duration::from_secs(5)));
        let date = httpdate::fmt_http_date(now + Duration::from_secs(8));
        assert_eq!(wait(&date), Some(Duration::from_secs(8)));
        assert_eq!(wait("10"), Some(MAX_SERVER_WAIT));
        assert_eq!(wait("11"), None);
        assert_eq!(wait("18446744073709551616"), None);
        assert_eq!(wait("bad date"), Some(Duration::ZERO));
        assert_eq!(parse_wait(&date, now + MAX_SERVER_WAIT), Duration::ZERO);
    }

    #[test]
    fn transient_transport_errors_only() {
        let retry = |kind: ErrorKind| {
            Failure::transport(ureq::Error::Io(kind.into()))
                .retry_after
                .is_some()
        };
        assert!(retry(ErrorKind::TimedOut));
        assert!(retry(ErrorKind::ConnectionReset));
        assert!(retry(ErrorKind::UnexpectedEof));
        assert!(!retry(ErrorKind::InvalidData));
        assert!(!retry(ErrorKind::PermissionDenied));
    }
}
