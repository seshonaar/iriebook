//! Transport helper for Tauri commands that perform blocking work.
//!
//! Tauri runs synchronous commands on the main thread. Loading an edition, reading
//! durable records or rendering an artifact must run on the async runtime's blocking
//! pool instead, so the webview can paint progress while the work completes.

/// Run blocking work on Tauri's blocking pool and map a worker join failure into the
/// command's string error channel.
pub(crate) async fn run<T: Send + 'static>(
    label: &'static str,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| format!("{label} worker failed: {error}"))?
}

/// Run an async workflow on the blocking pool through its own runtime entry point.
///
/// Used when a workflow queries the blocking-orchestrated resource adapters while the
/// caller wants the whole build (for example a virtual-book diff) off the main thread.
pub(crate) async fn run_future<T: Send + 'static>(
    label: &'static str,
    work: impl std::future::Future<Output = Result<T, String>> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || tauri::async_runtime::block_on(work))
        .await
        .map_err(|error| format!("{label} worker failed: {error}"))?
}

#[cfg(test)]
mod tests {
    use super::run;

    #[test]
    fn runs_work_off_the_calling_thread() {
        let caller = std::thread::current().id();
        let worker = tauri::async_runtime::block_on(async {
            run("test", || Ok(std::thread::current().id())).await
        })
        .unwrap();
        assert_ne!(caller, worker);
    }

    #[test]
    fn runs_async_work_off_the_calling_thread() {
        let caller = std::thread::current().id();
        let worker = tauri::async_runtime::block_on(async {
            super::run_future("test future", async { Ok(std::thread::current().id()) }).await
        })
        .unwrap();
        assert_ne!(caller, worker);
    }

    #[test]
    fn maps_a_worker_panic_into_the_command_error() {
        let error = tauri::async_runtime::block_on(async {
            run("test", || -> Result<(), String> {
                panic!("worker exploded")
            })
            .await
        })
        .unwrap_err();
        assert!(error.contains("test worker failed"));
    }
}
