//! ID3D10Multithread (装置と直ちの文脈が同じ装置の守りの旗と錠を見せる。guest/d3d10mt.golden)。
//!
//! Enter・Leave は守りの旗によらず装置の再帰する錠を取り、放す。待つスレッドは kome の合図で止め、放すスレッドが錠を渡して起こす。

use sake::win::leaf::Hooks;
use sake::win::ctx::DllState;
use sake::win::state;
use kome::ThreadId;
use sake::end::End;

use crate::dxgi::Dxgi;

/// 本体の出来事を受ける関数。
pub(crate) const HOOKS: Hooks = Hooks {
    thread_ended: Some(|loans, (win, _), thread| {
        let dxgi = Dxgi::lend(loans, win.process()).ok_or(state("dxgi の状態"))?.0;
        dxgi.forget_acquiring(thread);
        dxgi.forget_entering(thread)
    }),
    ..Hooks::NONE
};

impl Dxgi {
    /// 待ったまま終わったスレッドを、待つ者から除く。
    fn forget_entering(&mut self, thread: ThreadId) -> Result<(), End> {
        if let Some(entering) = self.entering.remove(&thread) {
            self.device_at_mut(entering.device)?.gate.forget(thread);
        }
        Ok(())
    }
}
