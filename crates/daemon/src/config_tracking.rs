//! What the daemon last took in from the configuration file, shared with the dashboard's saves and
//! the previews' threads, since a preview goes by the last accepted setting while the file as it
//! stands is refused.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ovenspring_core::config::AppConfig;

/// One per resident: the dashboard and the daemon hold clones of the same one.
#[derive(Clone, Default)]
pub struct ConfigTracking(Arc<Mutex<Tracked>>);

#[derive(Default)]
struct Tracked {
    /// The file's text as last compared, so a change is read once.
    text: Option<String>,
    /// Whether the last accepted configuration has a command that starts the product.
    starts_product: bool,
}

impl ConfigTracking {
    fn tracked(&self) -> MutexGuard<'_, Tracked> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether `text` is not the one last compared, which it becomes.
    pub(crate) fn changed(&self, text: &str) -> bool {
        let mut tracked = self.tracked();
        if tracked.text.as_deref() == Some(text) {
            return false;
        }
        tracked.text = Some(text.to_owned());
        true
    }

    pub(crate) fn accept(&self, app: &AppConfig) {
        self.tracked().starts_product = app.start.is_some();
    }

    /// Takes in `app` as the dashboard saved it. The next pass reads the file even when it holds
    /// the text compared before the save, as it does once the save is undone by hand.
    pub fn saved(&self, app: &AppConfig) {
        let mut tracked = self.tracked();
        tracked.text = None;
        tracked.starts_product = app.start.is_some();
    }

    pub(crate) fn starts_product(&self) -> bool {
        self.tracked().starts_product
    }
}
