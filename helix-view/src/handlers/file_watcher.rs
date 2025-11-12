use std::path::PathBuf;
use tokio::sync::mpsc::UnboundedSender;

/// Commands sent to the file watcher task
#[derive(Debug)]
pub enum FileWatcherCmd {
    /// Start watching a file path
    Watch(PathBuf),
    /// Stop watching a file path
    Unwatch(PathBuf),
}

/// Handler for automatic file reloading when files change on disk.
/// The actual watcher implementation is in helix-term.
pub struct FileWatcherHandler {
    pub command_tx: UnboundedSender<FileWatcherCmd>,
}

impl FileWatcherHandler {
    pub fn new(command_tx: UnboundedSender<FileWatcherCmd>) -> Self {
        Self { command_tx }
    }

    /// Start watching a file path for changes
    pub fn watch(&self, path: PathBuf) {
        let _ = self.command_tx.send(FileWatcherCmd::Watch(path));
    }

    /// Stop watching a file path
    pub fn unwatch(&self, path: PathBuf) {
        let _ = self.command_tx.send(FileWatcherCmd::Unwatch(path));
    }
}
