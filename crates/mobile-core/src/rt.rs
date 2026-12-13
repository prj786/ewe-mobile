//! Where background work runs. The Tauri build used `tauri::async_runtime`,
//! which works from any thread; `tokio::spawn` panics on a thread without a
//! reactor (Komble's lesson: SIGABRT ×4 on 2026-09-01). So [`spawn`] uses the
//! runtime the caller is on when there is one, and the crate's own small
//! runtime otherwise; [`block_on`] is for the headless verbs, which run
//! before any window or runtime exists.

use std::future::Future;
use std::sync::OnceLock;

use tokio::runtime::{Handle, Runtime};

fn own() -> &'static Runtime {
    static RT: OnceLock<Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("mobile-core")
            .enable_all()
            .build()
            .expect("mobile-core: a tokio runtime")
    })
}

/// Run `f` in the background, on the caller's runtime or the crate's own.
pub fn spawn<F>(f: F) -> tokio::task::JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    match Handle::try_current() {
        Ok(h) => h.spawn(f),
        Err(_) => own().spawn(f),
    }
}

/// Run `f` to the end on the crate's own runtime, from a thread that has none
/// (`main` before the window, a test). Never call it from inside a runtime.
pub fn block_on<F: Future>(f: F) -> F::Output {
    own().block_on(f)
}

#[cfg(test)]
mod tests {
    #[test]
    fn spawn_works_from_a_thread_without_a_runtime() {
        let h = super::spawn(async { 41 + 1 });
        assert_eq!(super::block_on(h).unwrap(), 42);
    }
}
