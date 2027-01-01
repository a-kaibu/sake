//! `dispatch_semaphore_t` と `dispatch_time` の呼び出し。数え方は [`sake_mac_core::semaphore`] が持つ。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::semaphore::{self, Deadline, FOREVER, Semaphore, TIMED_OUT, Waited};

use super::Done;
use crate::calls::{Service, Stop};
use crate::end::Case;
use sake_process::input::Input;

/// semaphore の番地として確保する長さ。
const BYTES: u64 = 8;

/// 覚えていない番地の semaphore への呼び出し (macOS の動きは確かめていない)。
const UNKNOWN: Stop = Stop::Unmeasured(Case::Semaphore);

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `dispatch_semaphore_create(value)`。負の値は NULL。
    pub(super) fn semaphore_made(&mut self, value: u64) -> Result<u64, Stop> {
        let Some(made) = Semaphore::new(value.cast_signed()) else { return Ok(0) };
        let at = self.allocate(BYTES)?;
        if at != 0 {
            self.libc.semaphores.insert(at, made);
        }
        Ok(at)
    }

    /// `dispatch_semaphore_signal(semaphore)`。待っているスレッドを起こせば 0 でない値。
    pub(super) fn semaphore_signalled(&mut self, at: u64) -> Result<u64, Stop> {
        Ok(u64::from(self.libc.semaphores.get_mut(&at).ok_or(UNKNOWN)?.signal()))
    }

    /// `dispatch_semaphore_wait(semaphore, deadline)`。
    pub(super) fn semaphore_waited(&mut self, at: u64, deadline: u64) -> Result<Done, Stop> {
        let thread = self.current_thread();
        let expired = semaphore::expired(Deadline(deadline), self.uptime());
        Ok(match self.libc.semaphores.get_mut(&at).ok_or(UNKNOWN)?.wait(thread, expired) {
            Waited::Taken => Done::Value(0),
            Waited::TimedOut => Done::Value(TIMED_OUT),
            Waited::Blocked if deadline == FOREVER.0 => Done::Blocked,
            Waited::Blocked => Done::Until(deadline),
        })
    }

    /// `dispatch_time(when, delta)`。
    pub(super) fn dispatched_time(&mut self, when: u64, delta: u64) -> Result<u64, Stop> {
        // (上のビットが立つ値は壁時計の時刻で、数え方は確かめていない)
        if when != FOREVER.0 && when.cast_signed() < 0 {
            return Err(UNKNOWN);
        }
        Ok(semaphore::later(Deadline(when), delta.cast_signed(), self.uptime()).0)
    }

    /// `dispatch_release(semaphore)`。使っている semaphore を放すと macOS はプロセスを止める。
    pub(super) fn released(&mut self, at: u64) -> Result<Done, Stop> {
        if !self.libc.semaphores.get(&at).ok_or(UNKNOWN)?.idle() {
            // (溜めた出力は書かれない)
            return Ok(Done::Trap);
        }
        self.libc.semaphores.remove(&at);
        self.libc.heap.release(at);
        Ok(Done::Value(0))
    }
}
