//! Owns in-flight model requests. A newer batch cancels obsolete work, including
//! requests waiting for a concurrency permit.
use std::{collections::HashMap, sync::{Arc, Mutex}};
use tokio::{sync::Semaphore, task::AbortHandle};

#[derive(Default)]
struct Batch {
    id: u64,
    tasks: HashMap<(String, String), (u64, AbortHandle)>,
}

pub(crate) struct TranslationRuntime {
    batch: Mutex<Batch>,
    pub permits: Arc<Semaphore>,
}

impl Default for TranslationRuntime {
    fn default() -> Self {
        Self { batch: Mutex::new(Batch::default()), permits: Arc::new(Semaphore::new(4)) }
    }
}

impl TranslationRuntime {
    pub fn begin(&self, id: u64) -> bool {
        let mut batch = self.batch.lock().unwrap_or_else(|error| error.into_inner());
        if id <= batch.id { return false; }
        for (_, (_, task)) in batch.tasks.drain() { task.abort(); }
        batch.id = id;
        true
    }

    pub fn track(&self, id: u64, provider: &str, model: &str, revision: u64, task: AbortHandle) {
        let mut batch = self.batch.lock().unwrap_or_else(|error| error.into_inner());
        let key = (provider.to_owned(), model.to_owned());
        if batch.id != id || batch.tasks.get(&key).is_some_and(|(current, _)| *current >= revision) {
            task.abort();
            return;
        }
        if let Some((_, previous)) = batch.tasks.insert(key, (revision, task)) { previous.abort(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_batch_cancels_running_and_late_registered_tasks() {
        tauri::async_runtime::block_on(async {
            let runtime = TranslationRuntime::default();
            assert!(runtime.begin(1));
            let old = tokio::spawn(std::future::pending::<()>());
            runtime.track(1, "provider", "model", 0, old.abort_handle());
            assert!(runtime.begin(2));
            assert!(old.await.unwrap_err().is_cancelled());
            assert!(!runtime.begin(1));
            let late = tokio::spawn(std::future::pending::<()>());
            runtime.track(1, "provider", "model", 0, late.abort_handle());
            assert!(late.await.unwrap_err().is_cancelled());
        });
    }

    #[test]
    fn new_revision_cancels_only_the_selected_model_and_rejects_late_registration() {
        tauri::async_runtime::block_on(async {
            let runtime = TranslationRuntime::default();
            assert!(runtime.begin(1));
            let first = tokio::spawn(std::future::pending::<()>());
            let other_provider = tokio::spawn(std::future::pending::<()>());
            let other_model = tokio::spawn(std::future::pending::<()>());
            runtime.track(1, "a", "model", 0, first.abort_handle());
            runtime.track(1, "b", "model", 0, other_provider.abort_handle());
            runtime.track(1, "a", "other", 0, other_model.abort_handle());
            let switched = tokio::spawn(std::future::pending::<()>());
            runtime.track(1, "a", "model", 2, switched.abort_handle());
            assert!(first.await.unwrap_err().is_cancelled());
            let late = tokio::spawn(std::future::pending::<()>());
            runtime.track(1, "a", "model", 1, late.abort_handle());
            assert!(late.await.unwrap_err().is_cancelled());
            assert!(!switched.is_finished());
            assert!(!other_provider.is_finished());
            assert!(!other_model.is_finished());
            assert!(runtime.begin(2));
            for task in [switched, other_provider, other_model] {
                assert!(task.await.unwrap_err().is_cancelled());
            }
        });
    }
}
