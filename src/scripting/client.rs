//! The script engine: it runs a script by handing each line to the main window as a command (see
//! [`crate::control`]) — it does not reach into the app's state. A background thread sends each
//! line over the app's channel, keeps each result under its variable so later lines can use it, and
//! waits (polling the `window` command's `busy` flag) until the visible cursor has finished a line
//! before the next. Log lines come back over a channel so the script window can show progress while
//! the engine runs on its own.

use crate::scripting::{self, Statement};
use serde_json::{json, Value};
use crate::control::Call;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

/// How many times (every 50 ms) the engine asks whether the cursor has settled before it gives up
/// on a line and goes on: a minute.
const IDLE_PATIENCE: u32 = 1200;

/// One line of progress from a running script.
#[derive(Clone, Debug)]
pub struct LogLine {
    pub line_no: usize,
    pub text: String,
    pub error: bool,
}

/// A handle to a running script: the log lines it sends, and a flag to tell it to stop.
pub struct Run {
    pub rx: Receiver<LogLine>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub done: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl Run {
    /// Ask the running script to stop after the current line.
    pub fn stop(&self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    /// Whether the run was asked to stop (it may still be winding down).
    pub fn stopping(&self) -> bool {
        self.stop.load(std::sync::atomic::Ordering::Relaxed)
    }
    /// Whether the run has finished (drained, errored or stopped).
    pub fn is_done(&self) -> bool {
        self.done.load(std::sync::atomic::Ordering::Relaxed)
    }
}

/// Start running a script on a background thread; `app` is where its commands go (the app's
/// [`crate::control::Bus`]). Parse errors are reported as the first (and only) log line.
pub fn start(text: &str, app: Sender<Call>) -> Run {
    let (tx, rx) = std::sync::mpsc::channel();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let statements = scripting::parse(text);
    let (stop_t, done_t) = (stop.clone(), done.clone());
    std::thread::Builder::new()
        .name("cnccraft-script".into())
        .spawn(move || {
            match statements {
                Ok(stmts) => run(stmts, Conn { app }, &tx, &stop_t),
                Err((line_no, msg)) => {
                    let _ = tx.send(LogLine { line_no, text: format!("Zeile {line_no}: {msg}"), error: true });
                }
            }
            done_t.store(true, std::sync::atomic::Ordering::Relaxed);
        })
        .ok();
    Run { rx, stop, done }
}

/// Run every statement in order, pausing between lines until the app is idle.
fn run(stmts: Vec<Statement>, conn: Conn, tx: &Sender<LogLine>, stop: &std::sync::atomic::AtomicBool) {
    let mut vars: HashMap<String, Value> = HashMap::new();
    let mut ok = true;
    for stmt in stmts {
        if stop.load(std::sync::atomic::Ordering::Relaxed) {
            let _ = tx.send(LogLine { line_no: stmt.line_no, text: "gestoppt".into(), error: false });
            ok = false;
            break;
        }
        // fill in $variable references from earlier results
        let args = match scripting::resolve(&stmt.args, &vars) {
            Ok(v) => v,
            Err(e) => {
                let _ = tx.send(LogLine { line_no: stmt.line_no, text: format!("{}: {e}", stmt.tool), error: true });
                ok = false;
                break;
            }
        };
        match conn.call_tool(&stmt.tool, &args) {
            // the app refused the line because the run was stopped meanwhile: that is the stop, not a fault
            Ok(_) if stop.load(std::sync::atomic::Ordering::Relaxed) => {
                let _ = tx.send(LogLine { line_no: stmt.line_no, text: "gestoppt".into(), error: false });
                ok = false;
                break;
            }
            Ok((text, is_error)) => {
                if let Some(name) = &stmt.bind {
                    let value = serde_json::from_str::<Value>(&text).unwrap_or_else(|_| Value::String(text.clone()));
                    vars.insert(name.clone(), value);
                }
                let _ = tx.send(LogLine { line_no: stmt.line_no, text: format!("{} → {}", stmt.tool, text), error: is_error });
                if is_error {
                    ok = false;
                    break; // a failed line stops the run, so a mistake is noticed
                }
            }
            Err(e) => {
                let _ = tx.send(LogLine { line_no: stmt.line_no, text: format!("{}: {e}", stmt.tool), error: true });
                ok = false;
                break;
            }
        }
        // wait until the visible cursor has finished this line's moves before the next
        conn.wait_until_idle(stop);
    }
    // a run that ended early (a failed line or Stop) leaves nothing half-done: close a recording the
    // script had started, so the next run can record again without "already running"
    if !ok {
        if let Ok((text, false)) = conn.call_tool("recording_stop", &json!({})) {
            let _ = tx.send(LogLine { line_no: 0, text: format!("recording stopped: {text}"), error: false });
        }
    }
    // when the run is over (any way it ended), take the captions off: a standing title must not
    // stay on screen after the script
    let _ = conn.call_tool("clear_overlays", &json!({}));
}

/// The way to the app: each command goes over its channel, and the answer comes back on one of its own.
struct Conn {
    app: Sender<Call>,
}

impl Conn {
    /// Hand a command to the app and return (text, is_error) of its result.
    fn call_tool(&self, name: &str, args: &Value) -> Result<(String, bool), String> {
        let (reply, answer) = std::sync::mpsc::channel();
        self.app.send(Call { tool: name.to_string(), args: args.clone(), reply }).map_err(|_| "the program is closing".to_string())?;
        // the app answers on its next frame; a long demo step can take a few seconds
        let result = answer.recv_timeout(Duration::from_secs(120)).map_err(|_| "no answer from the program".to_string())?;
        Ok((result.text, result.is_error))
    }

    /// Poll the `window` tool until its `busy` flag is false (the cursor has settled), or stop. A
    /// cursor that never settles is given up on after [`IDLE_PATIENCE`] polls; a wait for the
    /// presenter's key or click (`waiting_for`) has no limit — they may talk as long as they like.
    fn wait_until_idle(&self, stop: &std::sync::atomic::AtomicBool) {
        let mut patience = IDLE_PATIENCE;
        loop {
            if stop.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
            match self.call_tool("window", &json!({})) {
                Ok((text, _)) => {
                    let state = serde_json::from_str::<Value>(&text).unwrap_or(Value::Null);
                    if !state.get("busy").and_then(|b| b.as_bool()).unwrap_or(false) {
                        return;
                    }
                    let presenter = state.get("waiting_for").is_some_and(|w| !w.is_null());
                    if !presenter {
                        patience -= 1;
                        if patience == 0 {
                            return;
                        }
                    }
                }
                Err(_) => return,
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::{Bus, ToolResult};

    /// A script runs over the app's channel alone: each line arrives as a command, a result kept
    /// under a name fills a later line's `$name.field`, and the engine waits for `window` to say the
    /// cursor is done. Here a stand-in for the app answers.
    #[test]
    fn a_script_runs_over_the_channel_and_passes_results_on() {
        let bus = Bus::new();
        let run = start("c = draw_circle cx=10 cy=10 radius=5\nselect ids=[$c.id]\n", bus.tx.clone());
        let mut seen = vec![];
        while !run.is_done() {
            if let Ok(call) = bus.rx.recv_timeout(Duration::from_millis(20)) {
                let answer = match call.tool.as_str() {
                    "draw_circle" => ToolResult::ok(r#"{"id": "abc"}"#),
                    "window" => ToolResult::ok(r#"{"busy": false}"#),
                    _ => ToolResult::ok("done"),
                };
                if call.tool != "window" {
                    seen.push(format!("{} {}", call.tool, call.args));
                }
                let _ = call.reply.send(answer);
            }
        }
        assert!(seen[0].starts_with("draw_circle ") && seen[0].contains("\"radius\""), "{seen:?}");
        assert_eq!(seen[1], r#"select {"ids":["abc"]}"#);
        assert_eq!(seen[2], "clear_overlays {}", "the captions go when the run is over");
        let log: Vec<LogLine> = run.rx.try_iter().collect();
        assert!(log.iter().all(|l| !l.error), "{log:?}");
    }
}
