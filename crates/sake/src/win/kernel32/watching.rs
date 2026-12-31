//! ディレクトリの変化の通知の処理 ([`sake_winfiles::watching`]) の触る所を、呼び出しの文脈にする。

use kome::{Kernel, ProcessId};
use sake_winfiles::watches::Watches;
use sake_winfiles::watching::Watching;

use crate::win::ctx::Ctx;
use crate::win::handles::Handles;
use crate::win::kernel32::{Kernel32, needs};

/// 呼び出しの文脈を、通知の関数の触る所にする。
pub fn watching<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Watching {
    ctx
}

impl Watching for Ctx<'_, '_, Kernel32> {
    fn watches(&mut self) -> &mut Watches {
        needs::watches_mut(self)
    }

    fn handles(&mut self) -> &mut Handles {
        &mut self.parts().1.handles
    }

    fn kernel(&mut self) -> (&mut Kernel, ProcessId) {
        let process = self.process();
        (self.env().kernel, process)
    }
}
