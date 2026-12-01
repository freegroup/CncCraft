//! Shape plugins: JavaScript that turns a few values into outlines. It knows no window.

#[cfg(test)]
mod tests {
    use rquickjs::{Context, Runtime};
    use std::time::{Duration, Instant};

    #[test]
    fn the_engine_runs_and_an_endless_loop_is_stopped() {
        let rt = Runtime::new().unwrap();
        rt.set_memory_limit(32 * 1024 * 1024);
        let ctx = Context::full(&rt).unwrap();
        assert_eq!(ctx.with(|c| c.eval::<i32, _>("[1, 2, 3].map(x => x * 2).reduce((a, b) => a + b)")).unwrap(), 12);
        let started = Instant::now();
        rt.set_interrupt_handler(Some(Box::new(move || started.elapsed() > Duration::from_millis(200))));
        assert!(ctx.with(|c| c.eval::<(), _>("for (;;) {}")).is_err());
        assert!(started.elapsed() < Duration::from_secs(2));
        rt.set_interrupt_handler(None);
        assert!(ctx.with(|c| c.eval::<(), _>("let a = []; for (;;) a.push(new Array(1000).fill(1))")).is_err(), "out of memory is an error, not a crash");
    }
}
