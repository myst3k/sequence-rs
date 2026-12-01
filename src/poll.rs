//! Wait for an asynchronous transfer or rule execution to settle.

use std::future::Future;
use std::time::Duration;

use tokio::time::Instant;

use sequence_rs_model::rule::{RuleExecution, RuleExecutionId, RuleId};
use sequence_rs_model::transfer::{Transfer, TransferId};

use crate::{ClientError, ClientResult, Sequence};

/// How [`Sequence::wait_for_transfer`] and [`Sequence::wait_for_rule_execution`] poll.
#[derive(Debug, Clone)]
pub struct PollOptions {
    /// Delay before the second poll; grows by `multiplier` up to `max_interval`.
    pub initial_interval: Duration,
    pub max_interval: Duration,
    pub multiplier: f64,
    /// Overall budget; `None` waits indefinitely. ACH transfers can take days
    /// to complete, so size this to what you're waiting for.
    pub timeout: Option<Duration>,
    /// Return as soon as the resource is on hold (approval can take up to 72
    /// hours) instead of waiting for it to resolve.
    pub stop_on_hold: bool,
    /// Reads are eventually consistent: an id from a POST that just succeeded
    /// can briefly answer `404`. Such 404s are retried for this long.
    pub not_found_grace: Duration,
}

impl Default for PollOptions {
    fn default() -> Self {
        Self {
            initial_interval: Duration::from_secs(1),
            max_interval: Duration::from_secs(30),
            multiplier: 2.0,
            timeout: Some(Duration::from_secs(300)),
            stop_on_hold: true,
            not_found_grace: Duration::from_secs(10),
        }
    }
}

impl PollOptions {
    /// Delay before poll number `attempt + 1`, with equal jitter (half fixed,
    /// half random) so concurrent pollers spread out.
    fn delay(&self, attempt: u32) -> Duration {
        let exponent = i32::try_from(attempt).unwrap_or(i32::MAX);
        let base = self
            .initial_interval
            .mul_f64(self.multiplier.max(1.0).powi(exponent))
            .min(self.max_interval);
        base / 2 + base.mul_f64(rand::random::<f64>() / 2.0)
    }
}

impl Sequence {
    /// Poll `GET /transfers/{id}` until the transfer is terminal (or on hold,
    /// with `stop_on_hold`). Returns the last state seen.
    pub async fn wait_for_transfer(
        &self,
        id: &TransferId,
        options: &PollOptions,
    ) -> ClientResult<Transfer> {
        poll_until(
            options,
            || self.transfer(id),
            |t: &Transfer| {
                t.status.is_terminal() || (options.stop_on_hold && t.status.is_on_hold())
            },
        )
        .await
    }

    /// Poll `GET /rules/{ruleId}/executions/{id}` until the execution is
    /// terminal (or on hold, with `stop_on_hold`).
    pub async fn wait_for_rule_execution(
        &self,
        rule_id: &RuleId,
        execution_id: &RuleExecutionId,
        options: &PollOptions,
    ) -> ClientResult<RuleExecution> {
        poll_until(
            options,
            || self.rule_execution(rule_id, execution_id),
            |e: &RuleExecution| {
                e.summary.status.is_terminal()
                    || (options.stop_on_hold && e.summary.status.is_on_hold())
            },
        )
        .await
    }
}

async fn poll_until<T, F, Fut>(
    options: &PollOptions,
    mut fetch: F,
    done: impl Fn(&T) -> bool,
) -> ClientResult<T>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = ClientResult<T>>,
{
    let started = Instant::now();
    let run = async {
        let mut attempt = 0u32;
        loop {
            match fetch().await {
                Ok(value) if done(&value) => return Ok(value),
                Ok(_) => {}
                Err(err) if err.is_not_found() && started.elapsed() < options.not_found_grace => {}
                Err(err) => return Err(err),
            }
            tokio::time::sleep(options.delay(attempt)).await;
            attempt = attempt.saturating_add(1);
        }
    };
    match options.timeout {
        Some(budget) => tokio::time::timeout(budget, run)
            .await
            .unwrap_or(Err(ClientError::Timeout(budget))),
        None => run.await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_grows_and_caps_with_jitter_bounds() {
        let opts = PollOptions::default();
        for _ in 0..200 {
            let first = opts.delay(0);
            assert!(first >= Duration::from_millis(500) && first <= Duration::from_secs(1));
            let late = opts.delay(20);
            assert!(late >= Duration::from_secs(15) && late <= Duration::from_secs(30));
        }
    }
}
