//! 使った時間の処理 ([`sake_kernel32_core::thread::times`]) の触る所を、呼び出しの文脈にする。

use kome::Instant;
use sake_kernel32_core::handles::Object;
use sake_kernel32_core::thread::records::Lifespan;
use sake_kernel32_core::thread::times::Spent;
use sake_winapi::args::Handle;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs::{self, id_of};
use crate::win::step::stopped;

/// 呼び出しの文脈を、使った時間の関数の触る所にする。
pub fn spent<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Spent {
    ctx
}

impl Spent for Ctx<'_, '_, Kernel32> {
    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }

    fn object(&self, handle: Handle) -> Option<Object> {
        self.core().handles.get(handle)
    }

    fn caller(&self) -> Result<u32, Halt> {
        id_of(self, self.thread()).map_err(stopped)
    }

    fn process_life(&self) -> Lifespan {
        needs::process_life(self)
    }

    fn thread_life(&self, id: u32) -> Option<Lifespan> {
        needs::thread_life(self, id)
    }

    fn busy_nanos(&self) -> u64 {
        needs::busy_nanos(self)
    }

    fn now(&self) -> Instant {
        Ctx::now(self)
    }
}
