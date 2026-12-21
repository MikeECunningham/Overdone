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

/// Only the adapter and the resulting device/queue may go to the worker.
/// The HWND, swap chain and engine stay on the window thread. In particular
/// a late return from a stuck driver cannot touch the recovery GL window.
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
}

impl Startup {
    pub fn begin(dir: Option<&Path>, version: u32, vsync: bool) -> Self {
        let start = Instant::now();
        let file = dir.and_then(|dir| {
            fs::create_dir_all(dir).ok()?;
            File::create(dir.join("startup.txt")).ok()
        });
        let mut trace = Self { file, start };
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
    fn diagnostics_are_optional() {
        let mut trace = Startup::begin(None, 12, false);
        trace.note("No cache directory");
        trace.presented(120);
    }
}
