//! The script player glue: it runs a script through the script engine (see
//! [`crate::scripting::client`]), which hands each line to the main window as a command rather than
//! reaching into the app's state. The app only holds the running
//! handle and drains its log lines each frame for the window to show.

use super::App;
use crate::scripting::client::{LogLine, Run};

/// Every `teleprompt` text of `script`, in order: what the teleprompter shows now and, faint, the
/// ones still to come. A line that doesn't parse is skipped (the run reports that error itself).
fn upcoming_prompts(script: &str) -> Vec<String> {
    crate::scripting::parse(script)
        .unwrap_or_default()
        .into_iter()
        .filter(|s| s.tool == "teleprompt")
        .filter_map(|s| s.args.get("text").and_then(|t| t.as_str()).map(|t| t.trim().to_string()))
        .filter(|t| !t.is_empty())
        .collect()
}

/// The player state: the running script (if any) and the log collected so far.
#[derive(Default)]
pub(super) struct Script {
    run: Option<Run>,
    pub log: Vec<LogLine>,
}

impl App {
    /// Parse and start playing a script. A stale run is dropped first.
    pub(super) fn script_play(&mut self, text: &str) {
        self.script.log.clear();
        self.demo.on = true;
        self.presenter_start(upcoming_prompts(text));
        self.script.run = Some(crate::scripting::client::start(text, self.control.tx.clone()));
    }

    /// Stop playback (the running engine finishes its current line, then ends).
    pub(super) fn script_stop(&mut self) {
        if let Some(run) = &self.script.run {
            run.stop();
        }
    }

    /// Whether a script is still running.
    pub(super) fn script_playing(&self) -> bool {
        self.script.run.as_ref().is_some_and(|r| !r.is_done())
    }

    /// Each frame: drain the running script's log lines, and clear the handle once it has finished.
    pub(super) fn drive_script(&mut self, ctx: &egui::Context) {
        let Some(run) = &self.script.run else { return };
        let mut got = false;
        while let Ok(line) = run.rx.try_recv() {
            self.script.log.push(line);
            got = true;
        }
        if got || !run.is_done() {
            ctx.request_repaint();
        }
        if run.is_done() {
            // keep the handle so the log stays, but it reports done; a new play replaces it
        }
    }
}
