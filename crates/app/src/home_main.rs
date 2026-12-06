//! Windows shortcut entry. The editable window runs from the adjacent standalone Glyph.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod entry_files;
#[cfg(windows)]
mod launch;
#[cfg(windows)]
mod recovery_paths;
#[cfg(windows)]
use launch::Launch;
#[cfg(windows)]
#[allow(
    dead_code,
    reason = "Editor and library share storage types and the index writer."
)]
mod library;
#[cfg(windows)]
#[path = "packaged_previews.rs"]
mod library_previews;
#[cfg(all(windows, feature = "perf-probes"))]
#[path = "perf_clock.rs"]
mod perf;
#[cfg(windows)]
#[allow(
    dead_code,
    reason = "The editor also uses the asynchronous attachment API."
)]
mod shell_actions;
#[cfg(windows)]
#[allow(
    dead_code,
    reason = "The editor also consumes colors and labels from the shared palette."
)]
mod theme;
#[cfg(windows)]
mod windows_activation;
#[cfg(windows)]
mod windows_home;

#[cfg(windows)]
fn main() {
    launch::initialize_windows_loader();
    #[cfg(feature = "perf-probes")]
    perf::mark("main");
    let mut launch = Launch::requested();
    let mut placement = windows_home::Placement::inherited();
    if matches!(launch, Launch::Library) && !recovery_paths::pending() {
        if windows_activation::activate_existing() {
            return;
        }
        let (index, writer) = library::Library::open();
        let (index, action, visit) = windows_home::run(index, windows_home::Visit::default());
        drop(index);
        drop(writer);
        launch = action;
        placement = visit.placement;
    }
    if matches!(launch, Launch::Exit) {
        return;
    }
    let result = std::env::current_exe().and_then(|current| {
        let mut command = std::process::Command::new(current.with_file_name("Glyph.exe"));
        if let Some(p) = placement {
            command.env(windows_home::Placement::ENV, p.to_string());
        }
        match launch {
            Launch::File(path) => {
                command.arg(path);
            }
            Launch::New => {
                command.arg("--new");
            }
            Launch::Example => {
                command.arg("--sample");
            }
            Launch::Library | Launch::Exit | Launch::Resume => {}
        }
        command.spawn()
    });
    if let Err(error) = result {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
        let text: Vec<u16> = format!(
            "Could not open the Glyph editor. Keep Glyph.exe beside this application.\n\n{error}"
        )
        .encode_utf16()
        .chain(Some(0))
        .collect();
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                windows_sys::w!("Glyph"),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Run glyph for this platform.");
}
