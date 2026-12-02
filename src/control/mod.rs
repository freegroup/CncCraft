//! Driving CncCraft by commands, the way a person would: what a script line asks for. Every command
//! is a tool of its own ("every menu item, button and gesture is a command"): the strongly-typed ones
//! that take parameters (drawing a shape, creating a toolpath) and one per entry of the [`commands`]
//! catalog of menu items and buttons.
//!
//! The script engine runs on a thread of its own and hands each command to the app over a channel
//! ([`Bus`]); the app carries it out on its next frame (egui is single-threaded, so nothing touches
//! the UI from the thread) and sends a short result back. Pointer actions are played through the
//! visible [`crate::app::demo`] cursor, so a recording shows the mouse move and the clicks. Nothing
//! is reachable from outside the program.

pub mod commands;
mod tool;
pub(crate) mod tools;

pub use tool::ToolResult;

use serde_json::Value;
use std::sync::mpsc::{Receiver, Sender};

/// A command for the app, with a channel to send the result back.
pub struct Call {
    pub tool: String,
    pub args: Value,
    pub reply: Sender<ToolResult>,
}

/// The way in to the app: the script engine sends on `tx` (a clone for each run), the app drains
/// `rx` each frame.
pub struct Bus {
    pub tx: Sender<Call>,
    pub rx: Receiver<Call>,
}

impl Bus {
    pub fn new() -> Bus {
        let (tx, rx) = std::sync::mpsc::channel();
        Bus { tx, rx }
    }
}
