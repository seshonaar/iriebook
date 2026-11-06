//! One implementation of the durable-progress interval shared by detached model runs.
//!
//! The future owns the work; this driver only re-reads the durable operation on an interval so
//! a slow adapter shows current disk truth. It never retries, invents progress, or holds a value
//! that is not the operation record.

use anyhow::Result;
use std::{future::Future, time::Duration};

const PROGRESS_INTERVAL: Duration = Duration::from_millis(300);

pub(crate) async fn drive<F, T, V>(
    operation: &str,
    future: F,
    read: impl Fn() -> Result<V>,
    progress: Option<&(dyn Fn(V) + Send + Sync)>,
) -> Result<T>
where
    F: Future<Output = Result<T>>,
{
    tracing::info!(operation, "operation run driver entered");
    tokio::pin!(future);
    // Tell the caller what the record says before the first dispatch, so a slow adapter shows a
    // truthful starting state instead of an empty panel.
    if let Some(progress) = progress
        && let Ok(view) = read()
    {
        tracing::info!(operation, "operation progress emitting");
        progress(view);
        tracing::info!(operation, "operation progress emitted");
    }
    loop {
        tokio::select! {
            result = &mut future => return result,
            _ = tokio::time::sleep(PROGRESS_INTERVAL) => {
                if let Some(progress) = progress
                    && let Ok(view) = read()
                {
                    progress(view);
                }
            }
        }
    }
}
