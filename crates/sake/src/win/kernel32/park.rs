//! 番地ごとの列の関数の処理 ([`sake_kernel32_core::wait::park`]) の触る所を、呼び出しの文脈にする。錠とパイプの待ちも
//! 同じ起こす合図を使う。

use kome::{ObjectId, ProcessId, SignalOp, ThreadId};
use sake_kernel32_core::wait::calls::Clock;
pub use sake_kernel32_core::wait::park::Benches;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::env::Env;
use crate::win::kernel32::{Kernel32, ports};
use crate::win::state;
use crate::win::step::stopped;

/// 番地ごとの列と、スレッドごとの起こす合図。
pub type Parking = sake_kernel32_core::wait::parking::Parking<ThreadId, ObjectId>;

/// 表の行が処理の関数に渡す状態。
pub fn benches<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Benches {
    ctx
}

/// 合図で待つプロセス `process` のスレッド `thread` を起こす ([`ports::signal_of`] で作った合図で待っている)。
///
/// # 契約
/// - 拒む: 合図を作っていないスレッドか、合図を送れなければ `End`
/// - 後: 合図の数を 1 にする @test(sake::guests overlap::the_default_host_matches_windows)
pub fn wake(parking: &Parking, env: &mut Env<'_>, (process, thread): (ProcessId, ThreadId)) -> Result<(), End> {
    let signal = parking.signal(thread).ok_or(state("並んだスレッドの起こす合図が無い"))?;
    env.kernel.signal(process, signal, SignalOp::Set(1))?;
    Ok(())
}

impl Benches for Ctx<'_, '_, Kernel32> {
    fn caller(&self) -> ThreadId {
        self.thread()
    }

    fn parking(&mut self) -> &mut Parking {
        &mut self.dll_mut().parking
    }

    fn own_signal(&mut self) -> Result<ObjectId, Halt> {
        let thread = self.thread();
        ports::signal_of(self, thread).map_err(stopped)
    }

    fn raise(&mut self, signal: ObjectId) -> Result<(), Halt> {
        let process = self.process();
        self.env().kernel.signal(process, signal, SignalOp::Set(1))?;
        Ok(())
    }

    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }

    fn clock(&mut self) -> Clock<'_> {
        let now = self.env().started();
        Clock { periods: &self.core().periods, now }
    }
}
