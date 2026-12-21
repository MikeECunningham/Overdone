// SPDX-License-Identifier: Apache-2.0
//! The thread that records commands also owns the HWND. A driver or a
//! desktop mode switch can synchronously send it messages while we wait.
use super::*;
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::{WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT},
    UI::WindowsAndMessaging::{
        MsgWaitForMultipleObjectsEx, PeekMessageW, MSG, MWMO_INPUTAVAILABLE, PM_NOREMOVE,
        PM_QS_SENDMESSAGE, QS_SENDMESSAGE,
    },
};

const TIMEOUT: Duration = Duration::from_secs(4);

// Dispatch only sent messages. Never drain SDL/winit's posted input, window
// events or WM_QUIT, and don't start a second game tick inside the renderer.
fn wait(event: Option<HANDLE>, deadline: Instant) -> Result<bool> {
    let handles = event.as_slice();
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Ok(false);
        }
        let ms = remaining.as_millis().clamp(1, u32::MAX as u128 - 1) as u32;
        // SAFETY: the caller owns the live event throughout the wait. With
        // no handle, the call only waits for messages or the retry interval.
        let result = unsafe {
            MsgWaitForMultipleObjectsEx(Some(handles), ms, QS_SENDMESSAGE, MWMO_INPUTAVAILABLE)
        };
        match result {
            WAIT_OBJECT_0 if event.is_some() => return Ok(true),
            WAIT_FAILED => return Err(format!("DX12 wait: {}", std::io::Error::last_os_error())),
            WAIT_TIMEOUT => continue,
            n if n.0 == WAIT_OBJECT_0.0 + handles.len() as u32 => {
                // SAFETY: PeekMessage synchronously services SendMessage.
                // The local MSG is initialized even if no message was posted.
                unsafe {
                    let _ = PeekMessageW(
                        &mut MSG::default(),
                        None,
                        0,
                        0,
                        PM_NOREMOVE | PM_QS_SENDMESSAGE,
                    );
                }
            }
            _ => return Err(format!("unexpected DX12 wait result {result:?}")),
        }
    }
}

impl D12 {
    pub(super) fn ready(&self) -> Result {
        match &self.failure {
            None => Ok(()),
            Some(reason) => Err(reason.clone()),
        }
    }

    // A failed submission may leave a closed command list or an allocator
    // still in use. Never reset, submit or wait on that queue again.
    pub(super) fn fail(&mut self, why: String) -> String {
        if let Some(reason) = &self.failure {
            return reason.clone();
        }
        let detail = match unsafe { self.device.GetDeviceRemovedReason() } {
            Err(reason) => format!("{why} (device lost: {})", error(reason)),
            Ok(()) => {
                // Quiesce an unresponsive device before releasing allocations
                // that may still be referenced by work with no reliable fence.
                if unsafe { self.fence.GetCompletedValue() } < self.serial {
                    if let Ok(device) = self.device.cast::<ID3D12Device5>() {
                        unsafe { device.RemoveDevice() };
                    }
                }
                why
            }
        };
        self.failure = Some(detail.clone());
        detail
    }

    pub(super) fn wait_for(&mut self, value: u64) -> Result {
        self.ready()?;
        self.fence_wait(value).map_err(|e| self.fail(e))
    }

    fn fence_wait(&self, value: u64) -> Result {
        let mut completed = unsafe { self.fence.GetCompletedValue() };
        if completed < value {
            unsafe { self.fence.SetEventOnCompletion(value, self.event.0) }
                .map_err(|e| format!("SetEventOnCompletion: {}", error(e)))?;
            let deadline = Instant::now() + TIMEOUT;
            loop {
                let woke = wait(Some(self.event.0), deadline)?;
                // Device removal also signals fence events. A completion
                // at the previous timeout can leave the event signalled.
                // Only the actual fence value permits reuse of the batch.
                completed = unsafe { self.fence.GetCompletedValue() };
                if !woke || completed >= value {
                    break;
                }
            }
        }
        if completed == u64::MAX {
            Err(format!("DX12 device removed waiting for fence {value}"))
        } else if completed < value {
            Err(format!(
                "DX12 queue stalled at fence {completed}, waiting for {value}"
            ))
        } else {
            Ok(())
        }
    }

    pub(super) fn flip(&self, vsync: bool) -> Result {
        let params = DXGI_PRESENT_PARAMETERS::default();
        let present = || unsafe {
            self.swap
                .Present1(vsync.into(), DXGI_PRESENT_DO_NOT_WAIT, &params)
        };
        let mut status = present();
        if status == DXGI_ERROR_WAS_STILL_DRAWING {
            let deadline = Instant::now() + TIMEOUT;
            loop {
                let now = Instant::now();
                if now >= deadline {
                    return Err("DX12 display queue stalled during Present1".into());
                }
                wait(None, deadline.min(now + Duration::from_millis(1)))?;
                status = present();
                if status != DXGI_ERROR_WAS_STILL_DRAWING {
                    break;
                }
            }
        }
        status.ok().map_err(|e| format!("Present1: {}", error(e)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::{
        core::w,
        Win32::{
            Foundation::{HWND, LPARAM, WPARAM},
            System::Threading::SetEvent,
            UI::WindowsAndMessaging::*,
        },
    };

    #[test]
    fn wait_has_a_deadline_even_without_gpu_progress() -> Result {
        let event = Event(unsafe { CreateEventW(None, false, false, None) }.map_err(error)?);
        let deadline = Instant::now() + Duration::from_millis(20);
        assert!(!wait(Some(event.0), deadline)?);
        assert!(Instant::now() >= deadline);
        Ok(())
    }

    #[test]
    #[ignore = "needs a Windows desktop"]
    fn fence_wait_services_sent_messages_and_preserves_queued_input() -> Result {
        // Model a driver waiting for the owner of the HWND before it can
        // finish a submission. A plain kernel wait deadlocks this pair.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("Display test"),
                WS_POPUP,
                0,
                0,
                16,
                16,
                None,
                None,
                None,
                None,
            )
        }
        .map_err(error)?;
        let event = Event(unsafe { CreateEventW(None, false, false, None) }.map_err(error)?);
        let posted = WM_APP + 1;
        unsafe { PostMessageW(Some(hwnd), posted, WPARAM(1), LPARAM(0)) }.map_err(error)?;
        let target = hwnd.0 as usize;
        let signal = event.0 .0 as usize;
        // SAFETY: both handles are live until the sender joins. The window
        // owner alone pumps the synchronous message and destroys the HWND.
        let sender = std::thread::spawn(move || unsafe {
            let result = SendMessageTimeoutW(
                HWND(target as _),
                WM_NULL,
                WPARAM(0),
                LPARAM(0),
                SMTO_BLOCK,
                2000,
                None,
            );
            SetEvent(HANDLE(signal as _)).unwrap();
            result.0 != 0
        });
        let woke = wait(Some(event.0), Instant::now() + TIMEOUT);
        let replied = sender.join().unwrap();
        let mut msg = MSG::default();
        let pending = unsafe { PeekMessageW(&mut msg, Some(hwnd), posted, posted, PM_REMOVE) };
        unsafe { DestroyWindow(hwnd) }.map_err(error)?;
        assert!(woke? && replied);
        assert!(pending.as_bool() && msg.wParam.0 == 1);
        Ok(())
    }
}
