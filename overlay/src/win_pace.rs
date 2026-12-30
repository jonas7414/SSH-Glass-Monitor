use super::*;
use std::cell::Cell;
use windows_sys::Win32::{System::Threading::*, UI::Accessibility::*};

// Out-of-context callbacks run on the registering thread. Only watch the
// owning OxideTerm process, and coalesce multiple changes before a frame.
thread_local! {
    static CHANGED: Cell<bool> = const { Cell::new(true) };
}

unsafe extern "system" fn changed(
    _: HWINEVENTHOOK,
    event: u32,
    _: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if child == 0
        && (object == OBJID_WINDOW || object == OBJID_TITLEBAR)
        && matches!(
            event,
            EVENT_OBJECT_CREATE
                | EVENT_OBJECT_DESTROY
                | EVENT_OBJECT_SHOW
                | EVENT_OBJECT_HIDE
                | EVENT_OBJECT_LOCATIONCHANGE
                | EVENT_OBJECT_NAMECHANGE
                | EVENT_OBJECT_STATECHANGE
        )
    {
        CHANGED.set(true);
    }
}

pub struct WindowWatch {
    hook: HWINEVENTHOOK,
    next: Instant,
}
impl WindowWatch {
    pub unsafe fn new(pid: u32) -> Self {
        let hook = SetWinEventHook(
            EVENT_OBJECT_CREATE,
            EVENT_OBJECT_NAMECHANGE,
            null_mut(),
            Some(changed),
            pid,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        Self {
            hook,
            next: Instant::now(),
        }
    }
    pub fn pending(&self) -> bool {
        CHANGED.get()
    }
    pub fn refresh(&mut self, now: Instant) -> bool {
        if !CHANGED.replace(false) && now < self.next {
            return false;
        }
        // Reconcile missed events; preserve polling if a hook is unavailable.
        self.next = now + Duration::from_millis(if self.hook.is_null() { 40 } else { 500 });
        true
    }
}
impl Drop for WindowWatch {
    fn drop(&mut self) {
        if !self.hook.is_null() {
            unsafe {
                UnhookWinEvent(self.hook);
            }
        }
    }
}

// A local one-shot timer avoids spinning or changing system timer resolution.
pub struct Timer(HANDLE);
impl Timer {
    pub unsafe fn new() -> Self {
        Self(CreateWaitableTimerExW(
            null(),
            null(),
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            TIMER_ALL_ACCESS,
        ))
    }
    pub unsafe fn wait(&self, delay: Duration, animate: bool) {
        let ms = delay.as_nanos().div_ceil(1_000_000) as u32;
        if animate && !self.0.is_null() {
            // Bound this wait so a missed timer signal cannot leave the window
            // thread waiting indefinitely for the next mouse or keyboard event.
            let ticks = -((delay.as_nanos() / 100).max(1) as i64);
            if SetWaitableTimer(self.0, &ticks, 0, None, null(), 0) != 0
                && MsgWaitForMultipleObjects(1, &self.0, 0, ms.saturating_add(50), QS_ALLINPUT)
                    != WAIT_FAILED
            {
                return;
            }
        }
        MsgWaitForMultipleObjects(0, null(), 0, ms, QS_ALLINPUT);
    }
}
impl Drop for Timer {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}
