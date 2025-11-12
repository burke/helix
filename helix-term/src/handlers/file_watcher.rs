use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use arc_swap::ArcSwap;
use helix_view::events::{DocumentDidClose, DocumentDidOpen};
use helix_view::handlers::file_watcher::{FileWatcherCmd, FileWatcherHandler};
use helix_view::handlers::Handlers;
use helix_view::Editor;
use log::{debug, error, info, warn};
use notify_debouncer_mini::{new_debouncer, DebouncedEvent, Debouncer};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use crate::config::Config;
use crate::job;

/// Debounce timeout for file change events (250ms)
const DEBOUNCE_DURATION: Duration = Duration::from_millis(250);

/// Events sent from the watcher task to the handler
#[derive(Debug)]
pub enum FileWatcherEvent {
    /// A file was modified on disk
    FileChanged(PathBuf),
}

/// Creates and spawns a new file watcher handler
pub fn spawn(config: Arc<ArcSwap<Config>>) -> FileWatcherHandler {
    let (command_tx, command_rx) = unbounded_channel();
    let (event_tx, event_rx) = unbounded_channel();

    // Spawn the watcher task
    std::thread::spawn(move || {
        if let Err(err) = run_watcher(command_rx, event_tx) {
            error!("File watcher error: {}", err);
        }
    });

    // Spawn the event handler task
    tokio::spawn(handle_file_events(event_rx, config));

    FileWatcherHandler::new(command_tx)
}

/// Runs the file watcher in a blocking thread
fn run_watcher(
    mut command_rx: UnboundedReceiver<FileWatcherCmd>,
    event_tx: UnboundedSender<FileWatcherEvent>,
) -> Result<(), Box<dyn std::error::Error>> {
    // Create debounced watcher
    let (tx, rx) = std::sync::mpsc::channel();
    let mut debouncer: Debouncer<notify::RecommendedWatcher> =
        new_debouncer(DEBOUNCE_DURATION, tx)?;

    // Track which paths we're watching
    let mut watched_paths: HashSet<PathBuf> = HashSet::new();

    // Process commands and watcher events
    loop {
        // Check for commands (non-blocking)
        while let Ok(cmd) = command_rx.try_recv() {
            match cmd {
                FileWatcherCmd::Watch(path) => {
                    if !watched_paths.contains(&path) {
                        debug!("Starting watch on: {:?}", path);
                        if let Err(err) = debouncer
                            .watcher()
                            .watch(&path, notify::RecursiveMode::NonRecursive)
                        {
                            warn!("Failed to watch {:?}: {}", path, err);
                        } else {
                            watched_paths.insert(path);
                        }
                    }
                }
                FileWatcherCmd::Unwatch(path) => {
                    if watched_paths.remove(&path) {
                        debug!("Stopping watch on: {:?}", path);
                        if let Err(err) = debouncer.watcher().unwatch(&path) {
                            warn!("Failed to unwatch {:?}: {}", path, err);
                        }
                    }
                }
            }
        }

        // Wait for file system events (blocking, with timeout)
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Ok(events)) => {
                for event in events {
                    handle_debounced_event(event, &event_tx, &mut watched_paths, &mut debouncer);
                }
            }
            Ok(Err(err)) => {
                error!("File watcher error: {:?}", err);
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                // Timeout is normal, continue loop
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                // Channel closed, exit
                break;
            }
        }
    }

    Ok(())
}

/// Handle a debounced file system event
fn handle_debounced_event(
    event: DebouncedEvent,
    event_tx: &UnboundedSender<FileWatcherEvent>,
    watched_paths: &mut HashSet<PathBuf>,
    debouncer: &mut Debouncer<notify::RecommendedWatcher>,
) {
    let path = event.path;

    // Check if file still exists
    if !path.exists() {
        // File was deleted or renamed away
        debug!("File no longer exists, unwatching: {:?}", path);
        watched_paths.remove(&path);
        let _ = debouncer.watcher().unwatch(&path);
        return;
    }

    // File was modified, send event
    debug!("File changed: {:?}", path);
    let _ = event_tx.send(FileWatcherEvent::FileChanged(path));
}

/// Handle file change events and trigger reloads
async fn handle_file_events(
    mut event_rx: UnboundedReceiver<FileWatcherEvent>,
    config: Arc<ArcSwap<Config>>,
) {
    while let Some(event) = event_rx.recv().await {
        match event {
            FileWatcherEvent::FileChanged(path) => {
                // Check if auto-reload is enabled
                if !config.load().editor.auto_reload.enable {
                    continue;
                }

                debug!("Processing file change for reload: {:?}", path);

                // Dispatch a job to reload the file in the main editor thread
                job::dispatch_blocking(move |editor, _| {
                    if let Err(err) = reload_document(editor, &path) {
                        editor.set_error(format!("Failed to reload {}: {}", path.display(), err));
                    }
                });
            }
        }
    }
}

/// Reload a document from disk if it has no unsaved changes
fn reload_document(editor: &mut Editor, path: &PathBuf) -> anyhow::Result<()> {
    // Find the document by path
    let doc_id = editor
        .documents()
        .find(|doc| doc.path().map(|p| p == path).unwrap_or(false))
        .map(|doc| doc.id());

    let Some(doc_id) = doc_id else {
        debug!("Document not found for path: {:?}", path);
        return Ok(());
    };

    // Check if file still exists
    if !path.exists() {
        debug!("File no longer exists, skipping reload: {:?}", path);
        return Ok(());
    }

    // Check if document has unsaved changes
    let doc = editor
        .document(doc_id)
        .ok_or_else(|| anyhow::anyhow!("Document not found"))?;
    if doc.is_modified() {
        debug!(
            "Document has unsaved changes, skipping auto-reload: {:?}",
            path
        );
        return Ok(());
    }

    // Get a view for this document
    let view_id = editor.get_synced_view_id(doc_id);

    // Get mutable references to view and document separately
    // editor.tree and editor.documents are separate fields, so we can borrow both
    let view = editor.tree.get_mut(view_id);
    let doc = editor
        .documents
        .get_mut(&doc_id)
        .ok_or_else(|| anyhow::anyhow!("Document not found"))?;

    // Perform the reload
    doc.reload(view, &editor.diff_providers)?;

    info!("Auto-reloaded: {}", path.display());
    editor.set_status(format!("Reloaded {}", path.display()));

    Ok(())
}

/// Register hooks to watch/unwatch files when documents open/close
pub fn register_hooks(handlers: &Handlers) {
    use helix_event::register_hook;

    let tx = handlers.file_watcher.command_tx.clone();
    register_hook!(move |event: &mut DocumentDidOpen<'_>| {
        // Get the document from the editor using the document ID
        let Some(doc) = event.editor.document(event.doc) else {
            return Ok(());
        };
        let Some(path) = doc.path().map(|p| p.to_path_buf()) else {
            return Ok(());
        };
        let _ = tx.send(FileWatcherCmd::Watch(path));
        Ok(())
    });

    let tx = handlers.file_watcher.command_tx.clone();
    register_hook!(move |event: &mut DocumentDidClose<'_>| {
        // Get the path from the document being closed
        let Some(path) = event.doc.path().map(|p| p.to_path_buf()) else {
            return Ok(());
        };
        let _ = tx.send(FileWatcherCmd::Unwatch(path));
        Ok(())
    });
}
