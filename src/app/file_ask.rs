//! The system's file windows (open, save). On macOS such a window runs its own event loop while it
//! is open; opened in the middle of a frame, an event for the program arriving meanwhile (a repaint
//! asked for by a background thread) made winit stop the program ("tried to handle event while
//! another event is currently being handled"). So every file window is opened from a thread of its
//! own, which hands it to the main thread outside the frame, and what follows is done in the frame
//! after the answer came. One file window at a time.

use super::App;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// What the window asks for.
pub(super) enum Ask {
    /// One file to open.
    One,
    /// Any number of files to open.
    Many,
    /// Where to save a file.
    Save,
}

/// A file window that is open: its answer, and what is done with it.
pub(super) struct FileAsk {
    answer: Receiver<Vec<PathBuf>>,
    then: Box<dyn FnOnce(&mut App, Vec<PathBuf>)>,
}

impl App {
    /// Open `dialog`; `then` gets the files picked (never none: a cancelled window does nothing).
    pub(super) fn ask_files(&mut self, dialog: rfd::FileDialog, ask: Ask, then: impl FnOnce(&mut App, Vec<PathBuf>) + 'static) {
        // the self-test must never open a native file window: nobody would close it
        if self.selftest.is_some() || self.file_ask.is_some() {
            return;
        }
        let (tx, answer) = channel();
        std::thread::spawn(move || {
            let picked = match ask {
                Ask::One => dialog.pick_file().into_iter().collect(),
                Ask::Many => dialog.pick_files().unwrap_or_default(),
                Ask::Save => dialog.save_file().into_iter().collect(),
            };
            let _ = tx.send(picked);
        });
        self.file_ask = Some(FileAsk { answer, then: Box::new(then) });
    }

    /// Like [`Self::ask_files`], for one file.
    pub(super) fn ask_file(&mut self, dialog: rfd::FileDialog, ask: Ask, then: impl FnOnce(&mut App, PathBuf) + 'static) {
        self.ask_files(dialog, ask, move |app, mut picked| then(app, picked.remove(0)));
    }

    /// Every frame: when the open file window has answered, do what follows.
    pub(super) fn answer_file_ask(&mut self, ctx: &egui::Context) {
        let Some(ask) = &self.file_ask else { return };
        match ask.answer.try_recv() {
            Ok(picked) => {
                let ask = self.file_ask.take().expect("it is there");
                if !picked.is_empty() {
                    (ask.then)(self, picked);
                }
            }
            Err(TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            Err(TryRecvError::Disconnected) => self.file_ask = None,
        }
    }
}
