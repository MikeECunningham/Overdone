// SPDX-License-Identifier: Apache-2.0
//! Leave a short, unbuffered record of the last Direct3D launch. If the
//! process is closed inside a driver call, the OpenGL recovery launch
//! won't touch this file. No logging or file I/O on the steady-state path.
use std::{
    fs::{self, File},
    io::Write,
    path::Path,
    sync::mpsc::{sync_channel, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

// Once the game has built GPU state, swapping devices underneath it would
// invalidate every resource handle. Retry a failed first frame in a fresh
// client, after the old one releases its window, log and network sockets.
#[cfg(windows)]
const RETRY: &str = "OVERDONE_DX11_RECOVERY";
#[cfg(windows)]
static REQUESTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(windows)]
#[no_mangle]
pub extern "C" fn dx_retrying() -> bool {
    std::env::var_os(RETRY).is_some()
}

#[cfg(windows)]
pub(super) fn recover(version: u32, frames: u64) -> &'static str {
    if version != 12 {
        return "DirectX 11 failed. Next launch will use OpenGL.";
    }
    if frames == 0 && !dx_retrying() {
        REQUESTED.store(true, std::sync::atomic::Ordering::Relaxed);
        "First frame failed. Restarting with DirectX 11."
    } else {
        "Next launch will use DirectX 11."
    }
}

#[cfg(windows)]
#[no_mangle]
pub extern "C" fn dx_finish_recovery() {
    if !REQUESTED.swap(false, std::sync::atomic::Ordering::Relaxed) || dx_retrying() {
        return;
    }
    // No shell or path search. Keep the same Steam, data and profile
    // arguments. The child guard also covers a command-line DX12 override.
    let result = std::env::current_exe().and_then(|exe| {
        std::process::Command::new(exe)
            .args(std::env::args_os().skip(1))
            .env(RETRY, "1")
            .spawn()
    });
    if let Err(error) = result {
        eprintln!("Could not restart with DirectX 11: {error}");
    }
}

/// Only the adapter and the resulting device/queue may go to the worker.
/// The HWND, swap chain and engine stay on the window thread. In particular
/// a late return from a stuck driver cannot touch the replacement window.
pub(super) fn prepare<T: Send + 'static>(
    timeout: Duration,
    work: impl FnOnce() -> T + Send + 'static,
    mut pump: impl FnMut(),
) -> Result<T, String> {
    let deadline = Instant::now() + timeout;
    let (send, receive) = sync_channel(1);
    thread::Builder::new()
        .name("DX12 device".into())
        .spawn(move || {
            let _ = send.send(work());
        })
        .map_err(|e| format!("Cannot start DX12 device thread: {e}"))?;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err("Timed out creating the DX12 device and queue".into());
        }
        match receive.recv_timeout(left.min(Duration::from_millis(25))) {
            Ok(result) => return Ok(result),
            Err(RecvTimeoutError::Timeout) => pump(),
            Err(RecvTimeoutError::Disconnected) => return Err("DX12 device thread exited".into()),
        }
    }
}

pub(super) struct Startup {
    file: Option<File>,
    start: Instant,
    errors: u8,
}

impl Startup {
    pub fn begin(dir: Option<&Path>, version: u32, vsync: bool) -> Self {
        let start = Instant::now();
        let file = dir.and_then(|dir| {
            fs::create_dir_all(dir).ok()?;
            let path = dir.join("startup.txt");
            if version == 11
                && fs::read_to_string(&path).is_ok_and(|s| {
                    s.lines()
                        .next()
                        .is_some_and(|line| line.contains("DirectX 12,"))
                })
            {
                // A DX11 recovery should not erase the DX12 failure.
                let _ = fs::rename(&path, dir.join("startup-dx12.txt"));
            }
            File::create(path).ok()
        });
        let mut trace = Self {
            file,
            start,
            errors: 0,
        };
        trace.note(format_args!("DirectX {version}, vertical sync {vsync}"));
        trace
    }

    pub fn note(&mut self, what: impl std::fmt::Display) {
        if let Some(file) = self.file.as_mut() {
            let line = format!("{:>6} ms  {what}\n", self.start.elapsed().as_millis());
            if file.write_all(line.as_bytes()).is_err() {
                self.file = None;
            }
        }
    }

    pub fn presented(&mut self, frames: u64) {
        match frames {
            1 => self.note("First game frame presented"),
            3 => self.note("Three game frames presented"),
            120 => {
                self.note("Startup complete");
                self.file = None;
            }
            _ => {}
        }
    }

    pub fn error(&mut self, reason: &str) {
        if self.file.is_some() && self.errors < 5 {
            self.errors += 1;
            self.note(format_args!("Graphics error: {reason}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn driver_can_wait_for_the_window_owner() {
        let owner = thread::current().id();
        let (answer, reply) = sync_channel(1);
        let result = prepare(
            Duration::from_secs(5),
            move || reply.recv().unwrap(),
            || {
                assert_eq!(owner, thread::current().id());
                let _ = answer.try_send(123);
            },
        );
        assert_eq!(result, Ok(123));
    }

    #[test]
    fn timeout_does_not_join_an_unresponsive_driver() {
        let (release, block) = sync_channel(1);
        let (done, finished) = sync_channel(1);
        let result = prepare(
            Duration::from_millis(40),
            move || {
                let _ = block.recv_timeout(Duration::from_secs(5));
                let _ = done.send(());
            },
            || {},
        );
        assert!(result.unwrap_err().contains("Timed out"));
        release.send(()).unwrap();
        finished.recv_timeout(Duration::from_secs(5)).unwrap();
    }

    #[test]
    fn records_last_stage_before_shutdown_and_stops_after_startup() {
        let dir = std::env::temp_dir().join(format!("overdone-dx-trace-{}", std::process::id()));
        let path = dir.join("startup.txt");
        let mut trace = Startup::begin(Some(&dir), 12, true);
        trace.note("Creating device");
        // Read it while it's still open, as when diagnosing a hang.
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("DirectX 12"));
        assert!(text.ends_with("Creating device\n"));
        for n in 1..=120 {
            trace.presented(n);
        }
        trace.note("After launch");
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("First game frame presented"));
        assert!(text.ends_with("Startup complete\n"));
        assert_eq!(text.lines().count(), 5);
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn recovery_preserves_the_first_error_and_limits_repeats() {
        let dir = std::env::temp_dir().join(format!("overdone-dx-fallback-{}", std::process::id()));
        let previous = dir.join("startup-dx12.txt");
        let path = dir.join("startup.txt");
        {
            let mut trace = Startup::begin(Some(&dir), 12, false);
            trace.error("Queue submission rejected");
            for _ in 0..100 {
                trace.error("No storage");
            }
        }
        for _ in 0..2 {
            let mut trace = Startup::begin(Some(&dir), 11, false);
            trace.presented(120);
        }
        let dx12 = fs::read_to_string(&previous).unwrap();
        assert!(dx12.contains("Queue submission rejected"));
        assert_eq!(dx12.matches("Graphics error:").count(), 5);
        let dx11 = fs::read_to_string(&path).unwrap();
        assert!(dx11.contains("DirectX 11,"));
        assert!(dx11.ends_with("Startup complete\n"));
        fs::remove_file(path).unwrap();
        fs::remove_file(previous).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn diagnostics_are_optional() {
        let mut trace = Startup::begin(None, 12, false);
        trace.note("No cache directory");
        trace.presented(120);
    }
}
