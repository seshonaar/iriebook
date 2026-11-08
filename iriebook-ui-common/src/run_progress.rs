//! One implementation of the durable-progress interval shared by detached model runs.
//!
//! The future owns the work; this driver only re-reads the durable operation on an interval so
//! a slow adapter shows current disk truth. It never retries, invents progress, or holds a value
//! that is not the operation record.

use anyhow::{Context, Result};
use std::{future::Future, time::Duration};

const PROGRESS_INTERVAL: Duration = Duration::from_millis(300);

/// Detach one durable run from its host. The runtime guard belongs here so every model
/// operation refuses outside a runtime instead of aborting the process across an FFI boundary.
/// Error shaping and the single finish call are shared; the future still owns its own work.
pub(crate) fn spawn_detached<F, T>(
    context: &'static str,
    future: F,
    finish: impl FnOnce(std::result::Result<T, String>) + Send + 'static,
) -> Result<tokio::task::JoinHandle<()>>
where
    F: Future<Output = Result<T>> + Send + 'static,
    T: Send + 'static,
{
    let runtime = tokio::runtime::Handle::try_current().context(context)?;
    Ok(runtime.spawn(async move {
        let result = future.await.map_err(|error| format!("{error:#}"));
        finish(result);
    }))
}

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
