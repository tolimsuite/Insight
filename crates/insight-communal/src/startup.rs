//! Bounded retries for dependencies that start alongside the application.

use std::future::Future;
use std::time::Duration;

const STARTUP_RETRY_INITIAL_DELAY: Duration = Duration::from_millis(500);
const STARTUP_RETRY_MAX_DELAY: Duration = Duration::from_secs(2);

/// Total attempts for a dependency that may still be starting.
pub const STARTUP_ATTEMPTS: u32 = 20;

/// Run an asynchronous startup dependency check until it succeeds or its attempts are exhausted.
pub async fn retry_until_ready<T, E, F, Fut>(
    operation: &str,
    attempts: u32,
    mut attempt: F,
) -> Result<T, E>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, E>>,
    E: std::fmt::Display,
{
    let max_attempts = attempts.max(1);
    let mut delay = STARTUP_RETRY_INITIAL_DELAY;
    for number in 1..=max_attempts {
        match attempt().await {
            Ok(value) => return Ok(value),
            Err(error) if number == max_attempts => return Err(error),
            Err(error) => {
                tracing::warn!(
                    operation,
                    attempt = number,
                    max_attempts,
                    %error,
                    "startup dependency is not ready; retrying"
                );
                tokio::time::sleep(delay).await;
                delay = (delay * 2).min(STARTUP_RETRY_MAX_DELAY);
            }
        }
    }
    unreachable!("the final attempt returns its result")
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    #[tokio::test(start_paused = true)]
    async fn retries_until_the_dependency_becomes_ready() {
        let calls = AtomicU32::new(0);
        let result: Result<u32, &'static str> = retry_until_ready("test dependency", 4, || {
            let call = calls.fetch_add(1, Ordering::SeqCst) + 1;
            async move { if call < 3 { Err("not ready") } else { Ok(call) } }
        })
        .await;

        assert_eq!(result.expect("the third attempt succeeds"), 3);
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn stops_after_the_attempt_budget() {
        let calls = AtomicU32::new(0);
        let result: Result<(), &'static str> = retry_until_ready("test dependency", 3, || {
            calls.fetch_add(1, Ordering::SeqCst);
            async { Err("still unavailable") }
        })
        .await;

        assert_eq!(
            result.expect_err("the last error is returned"),
            "still unavailable"
        );
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }
}
