//! Running a plugin's JavaScript, each time in a fresh engine, within limits.

use crate::Problem;
use rquickjs::{CatchResultExt, CaughtError, Context, Ctx, Module, Runtime};
use std::time::{Duration, Instant};

/// How long one run of a plugin may take.
pub const TIME: Duration = Duration::from_secs(2);
/// How much memory one run of a plugin may use.
pub const MEMORY: usize = 64 * 1024 * 1024;
const STACK: usize = 512 * 1024;
/// The name the plugin's own lines carry in an error's stack.
const FILE: &str = "plugin.js";

/// What every plugin finds: the drawing commands, and nothing that differs from run to run.
const PRELUDE: &str = include_str!("prelude.js");

/// Load `source` as a module and evaluate `driver` with it; the result is the driver's string.
pub fn run(source: &str, driver: &str) -> Result<String, Problem> {
    let rt = Runtime::new().map_err(|e| Problem::new(e.to_string()))?;
    rt.set_memory_limit(MEMORY);
    rt.set_max_stack_size(STACK);
    let started = Instant::now();
    rt.set_interrupt_handler(Some(Box::new(move || started.elapsed() > TIME)));
    let ctx = Context::full(&rt).map_err(|e| Problem::new(e.to_string()))?;
    let result = ctx.with(|ctx| {
        ctx.eval::<(), _>(PRELUDE).catch(&ctx).map_err(problem)?;
        let plugin = load(&ctx, source).catch(&ctx).map_err(problem)?;
        ctx.globals().set("__plugin", plugin).catch(&ctx).map_err(problem)?;
        ctx.eval::<String, _>(driver).catch(&ctx).map_err(problem)
    });
    result.map_err(|p| if started.elapsed() > TIME { Problem { message: t!("Das Plugin braucht zu lange und wurde abgebrochen"), ..p } } else { p })
}

fn load<'js>(ctx: &Ctx<'js>, source: &str) -> rquickjs::Result<rquickjs::Value<'js>> {
    let (module, done) = Module::declare(ctx.clone(), FILE, source)?.eval()?;
    done.finish::<()>()?;
    module.get("default")
}

fn problem(error: CaughtError) -> Problem {
    match error {
        CaughtError::Exception(e) => Problem { message: e.message().unwrap_or_default(), line: e.stack().as_deref().and_then(line_in) },
        CaughtError::Value(v) => Problem::new(v.as_string().and_then(|s| s.to_string().ok()).unwrap_or_else(|| t!("Unbekannter Fehler im Plugin"))),
        CaughtError::Error(e) => Problem::new(e.to_string()),
    }
}

/// The plugin's own line in a stack: the first place in its file.
fn line_in(stack: &str) -> Option<u32> {
    let at = stack.find(&format!("{FILE}:"))? + FILE.len() + 1;
    stack[at..].split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}
