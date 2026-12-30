//! COM の初期化の、実行の側。状態と処理の関数は [`sake_ole32_core::coinit`]。

use kome::ThreadId;
pub use sake_ole32_core::coinit::{Apartment, Com, Entered};
use sake_ole32_core::coinit::calls::{Companions, Entering};

use crate::win::Windows;
use crate::win::companions::{Deed, Deeds};
use crate::win::ctx::{Ctx, DllState};

impl Companions for Deeds {
    fn entered(&mut self, apartment: Apartment) {
        self.mark(match apartment {
            Apartment::Single => Deed::SingleApartment,
            Apartment::Multi => Deed::MultiApartment,
        });
    }

    fn unmeasured(&mut self) {
        self.mark(Deed::Unmeasured);
    }
}

/// 呼んだスレッドの初期化の状態。ole32 と combase の表の行が同じ回数を見る。
pub fn entering<'a, D: DllState>(ctx: &'a mut Ctx<'_, '_, D>) -> Entering<'a> {
    let thread = ctx.thread();
    let (win, _) = ctx.whole();
    let ole32 = &mut win.own.ole32;
    Entering { com: &mut ole32.co_init, errors: &mut ole32.errors, ole_used: &mut ole32.drops.used, companions: &mut win.core.deeds, thread }
}

/// ole32 の外の DLL (combase・rpcrt4) が使う、プロセスの COM の状態の口。
impl Windows {
    /// スレッド `thread` が COM を初期化しているか ([`Com::initialized`])。
    ///
    /// # 契約
    /// - 後: CoInitialize の回数が 0 でなければ真 @test(sake::guests winrtinit::the_default_host_matches_windows)
    #[must_use]
    pub fn com_initialized(&self, thread: ThreadId) -> bool {
        self.own.ole32.co_init.initialized(thread)
    }

    /// 次の版 4 の GUID ([`Com::next_guid`])。
    ///
    /// # 契約
    /// - 後: まだ渡していない GUID @test(sake::guests uuid::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> [u8; 16])]
    pub fn next_guid(&mut self) -> [u8; 16] {
        self.own.ole32.co_init.next_guid()
    }
}
