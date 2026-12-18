//! RoboHelper: AI actions on the selected text or on a region of the screen.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod host;
mod logging;
mod monitor;
mod platform;
mod theme;
mod tray;
mod ui;
mod worker;

use std::error::Error;

use robo_core::storage::Storage;
use winit::event_loop::EventLoop;

use app::{App, AppEvent};
use platform::RemoteCommand;

fn main() {
    let directory = platform::data_directory();
    logging::start(&directory);
    if let Err(error) = run(Storage::new(directory)) {
        log::error!("RoboHelper stopped: {error}");
        std::process::exit(1);
    }
}

fn run(storage: Storage) -> Result<(), Box<dyn Error>> {
    let command = std::env::args()
        .nth(1)
        .and_then(|argument| RemoteCommand::by_name(&argument));

    let mut builder = EventLoop::<AppEvent>::with_user_event();
    #[cfg(target_os = "linux")]
    {
        // Wayland does not let a window choose where it appears; XWayland does.
        use winit::platform::x11::EventLoopBuilderExtX11 as _;
        if std::env::var_os("DISPLAY").is_some() {
            builder.with_x11();
        }
    }
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS as _};
        // No dock icon: the application lives in the menu bar.
        builder.with_activation_policy(ActivationPolicy::Accessory);
    }
    let event_loop = builder.build()?;

    let remote = event_loop.create_proxy();
    let first = platform::single_instance(command, move |command| {
        let _ = remote.send_event(AppEvent::Remote(command));
    });
    if !first {
        return Ok(());
    }

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let proxy = event_loop.create_proxy();
    if let Some(command) = command {
        let _ = proxy.send_event(AppEvent::Remote(command));
    }
    let mut app = App::new(storage, proxy, runtime);
    log::info!("RoboHelper {} started", env!("CARGO_PKG_VERSION"));
    event_loop.run_app(&mut app)?;
    Ok(())
}
