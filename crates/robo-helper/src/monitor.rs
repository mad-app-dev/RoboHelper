//! The thread that turns the raw input of the global hook into actions.

use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use robo_core::input::{Action, InputProcessor};

use crate::platform;

/// The processor, shared so that the settings can change what it looks for.
#[derive(Clone, Default)]
pub struct Monitor(Arc<Mutex<InputProcessor>>);

impl Monitor {
    pub fn lock(&self) -> MutexGuard<'_, InputProcessor> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Installs the hook and reports what it sees. The hook itself only queues the
    /// events: the system drops hooks that take too long.
    pub fn start(&self, report: impl Fn(Action) + Send + 'static) -> Result<(), String> {
        let (sender, events) = channel();
        let processor = self.clone();
        std::thread::Builder::new()
            .name("input".into())
            .spawn(move || loop {
                let deadline = processor.lock().deadline();
                let event = match deadline {
                    Some(deadline) => {
                        events.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    }
                    None => events.recv().map_err(|_| RecvTimeoutError::Disconnected),
                };
                let action = match event {
                    Ok(event) => processor.lock().handle(event, Instant::now()),
                    Err(RecvTimeoutError::Timeout) => processor.lock().poll(Instant::now()),
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                if let Some(action) = action {
                    report(action);
                }
            })
            .map_err(|error| error.to_string())?;
        platform::start_hook(move |event| {
            let _ = sender.send(event);
        })
    }
}
