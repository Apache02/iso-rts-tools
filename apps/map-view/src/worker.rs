//! Loading maps outside the window's thread.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};

use game_files::Places;

use crate::load::{LoadedMap, Loader};

/// What came of a request.
pub struct Loaded {
    pub number: u64,
    pub path: PathBuf,
    pub result: Result<LoadedMap, String>,
}

/// Numbers the requests, so that only the result of the latest is shown.
#[derive(Default)]
pub struct Loads {
    latest: u64,
    pending: bool,
}

impl Loads {
    /// The number of a new request, which replaces the one before.
    pub fn request(&mut self) -> u64 {
        self.latest += 1;
        self.pending = true;
        self.latest
    }

    /// Whether the result of this request is to be shown.
    pub fn finish(&mut self, number: u64) -> bool {
        let is_latest = number == self.latest;
        if is_latest {
            self.pending = false;
        }
        is_latest
    }

    /// Whether a load is under way.
    pub fn pending(&self) -> bool {
        self.pending
    }
}

/// The thread that owns the [`Loader`]. It ends when this is dropped.
pub struct Worker {
    requests: Sender<(u64, PathBuf)>,
}

impl Worker {
    /// Starts the thread; it hands every result to `deliver`.
    pub fn start(places: Places, deliver: impl Fn(Loaded) + Send + 'static) -> Worker {
        let (requests, received) = mpsc::channel::<(u64, PathBuf)>();
        std::thread::spawn(move || {
            let mut loader = Loader::new(places);
            while let Ok(first) = received.recv() {
                // Requests that were replaced while another map loaded are passed over.
                let (number, path) = received.try_iter().last().unwrap_or(first);
                // A panic here would leave the window waiting for ever.
                let result = catch_unwind(AssertUnwindSafe(|| loader.load(&path)))
                    .unwrap_or_else(|_| Err(format!("{}: failed to load", path.display())));
                deliver(Loaded {
                    number,
                    path,
                    result,
                });
            }
        });
        Worker { requests }
    }

    pub fn load(&self, number: u64, path: PathBuf) {
        // The thread ends only after this sender is dropped.
        let _ = self.requests.send((number, path));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_game::{map_text, write};
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn only_the_latest_load_counts() {
        let mut loads = Loads::default();
        assert!(!loads.pending());
        let [first, second] = [loads.request(), loads.request()];
        assert!(!loads.finish(first));
        assert!(loads.pending(), "the second is still loading");
        assert!(loads.finish(second));
        assert!(!loads.pending());

        let [first, second] = [loads.request(), loads.request()];
        assert!(loads.finish(second));
        assert!(!loads.finish(first), "the first came late");
        assert!(!loads.pending());
    }

    #[test]
    fn the_worker_answers_each_request_with_its_number() {
        let folder = write("worker", vec![]);
        let path = folder.path().join("a.map");
        std::fs::write(&path, map_text("TEMPERATE", "", &[], &[])).unwrap();
        let places = Places {
            flag: Some(folder.path().to_path_buf()),
            working_dir: folder.path().to_path_buf(),
            vera_dir: None,
        };
        let (results, received) = mpsc::channel();
        let worker = Worker::start(places, move |loaded| {
            let _ = results.send(loaded);
        });
        let next = || received.recv_timeout(Duration::from_secs(30)).unwrap();
        worker.load(1, path.clone());
        let loaded = next();
        assert_eq!((loaded.number, loaded.path), (1, path));
        assert!(loaded.result.is_ok());
        worker.load(2, folder.path().join("gone.map"));
        let failed = next();
        assert_eq!(failed.number, 2);
        assert!(failed.result.is_err());
    }
}
