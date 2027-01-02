//! オブジェクトを返す: ホストの持つ中身を忘れ、指していた弱い参照を 0 にして、メモリを返す。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_process::input::Input;

use super::Messaging;
use crate::calls::{Service, Stop};

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `at` のオブジェクトを返す。
    pub(super) fn free_object(&mut self, messaging: &mut Messaging, at: u64) -> Result<(), Stop> {
        messaging.strings.remove(&at);
        let (buffer, owned) = messaging.held.forget(at);
        for object in owned {
            messaging.objects.autorelease(object);
        }
        self.release_buffer(buffer)?;
        messaging.values.forget(at, &mut messaging.objects);
        forget_app(messaging, at)?;
        for place in messaging.weak.cleared(at) {
            self.give(place, &0_u64.to_le_bytes())?;
        }
        if messaging.objects.free(at) && !self.libc.heap.release(at) {
            return Err(Stop::End(crate::end::state("オブジェクトのメモリが確保の帳簿に無い")));
        }
        Ok(())
    }

    /// 中身の置き場所を返す。
    fn release_buffer(&mut self, buffer: Option<u64>) -> Result<(), Stop> {
        let Some(buffer) = buffer else { return Ok(()) };
        if self.libc.heap.release(buffer) { Ok(()) } else { Err(Stop::End(crate::end::state("データのメモリが確保の帳簿に無い"))) }
    }
}

/// AppKit の持つ中身を忘れる。
fn forget_app(messaging: &mut Messaging, at: u64) -> Result<(), Stop> {
    match &mut messaging.app {
        Some(app) => app.forget(at),
        None => Ok(()),
    }
}
