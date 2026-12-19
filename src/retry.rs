//! Retry one DNS assignment at a time. Never replay earlier hosts in a batch.
use anyhow::{Result, anyhow, bail};
use std::io::ErrorKind;
use std::time::{Duration, SystemTime};
use url::Url;

const REQUEST_TIMEOUT_SECS: u64 = 10;
const MAX_BODY: usize = 64 * 1024;
const MAX_SERVER_WAIT: Duration = Duration::from_secs(10);
const BACKOFF_MS: [u64; 2] = [1_000, 2_000];

struct Failure {
    message: String,
    // None means permanent. Zero means normal backoff without a server hint.
    retry_after: Option<Duration>,
}

impl Failure {
    fn transport(error: minreq::Error) -> Self {
        // Do not print errors from the HTTP client. They can include the secret URL.
        let transient = match &error {
            minreq::Error::AddressNotFound => true,
            minreq::Error::IoError(e) => matches!(
                e.kind(),
                ErrorKind::TimedOut
                    | ErrorKind::WouldBlock
                    | ErrorKind::Interrupted
                    | ErrorKind::ConnectionReset
                    | ErrorKind::ConnectionAborted
                    | ErrorKind::ConnectionRefused
                    | ErrorKind::BrokenPipe
                    | ErrorKind::UnexpectedEof
                    | ErrorKind::NetworkUnreachable
                    | ErrorKind::HostUnreachable
            ),
            _ => false,
        };
        let message = match error {
            minreq::Error::IoError(e) => format!("Network error ({})", e.kind()),
            minreq::Error::AddressNotFound => "Address not found".into(),
            _ => "HTTP or TLS protocol error".into(),
        };
        Self {
            message,
            retry_after: transient.then_some(Duration::ZERO),
        }
    }

    fn status(code: i32, header: Option<&str>, now: SystemTime) -> Self {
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

fn request(url: &Url) -> Result<Vec<u8>, Failure> {
    let response = minreq::get(url.as_str())
        .with_follow_redirects(false)
        .with_max_headers_size(32_768)
        .with_max_status_line_length(4096)
        .with_timeout(REQUEST_TIMEOUT_SECS)
        .send_lazy()
        .map_err(Failure::transport)?;

    if !(200..300).contains(&response.status_code) {
        return Err(Failure::status(
            response.status_code,
            response.headers.get("retry-after").map(String::as_str),
            SystemTime::now(),
        ));
    }

    let length = response
        .headers
        .get("content-length")
        .and_then(|s| s.trim().parse::<usize>().ok());
    let mut body = Vec::new();
    for byte in response {
        if body.len() == MAX_BODY {
            return Err(Failure {
                message: "Response too large".into(),
                retry_after: None,
            });
        }
        body.push(byte.map_err(Failure::transport)?.0);
    }
    // minreq can return a short body on EOF without reporting an I/O error.
    if length.is_some_and(|expected| expected > body.len()) {
        return Err(Failure::transport(minreq::Error::IoError(
            ErrorKind::UnexpectedEof.into(),
        )));
    }
    Ok(body)
}

pub fn fetch(url: &Url) -> Result<String> {
    let mut windows = BACKOFF_MS.into_iter();
    loop {
        match request(url) {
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
    fn status_allowlist() {
        for code in [408, 429, 500, 502, 503, 504] {
            let failure = Failure::status(code, None, SystemTime::UNIX_EPOCH);
            assert_eq!(failure.retry_after, Some(Duration::ZERO));
        }
        for code in [301, 400, 401, 403, 404, 501, 505] {
            let failure = Failure::status(code, Some("2"), SystemTime::UNIX_EPOCH);
            assert_eq!(failure.retry_after, None);
        }
    }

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
            Failure::transport(minreq::Error::IoError(kind.into()))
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
