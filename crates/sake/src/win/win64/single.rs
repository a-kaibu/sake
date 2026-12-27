//! x64 から呼んだ両方の幅の関数の、単精度の小数の答え。

use kome::ThreadId;
use sake_x64::XmmReg;

use super::WideTask;
use super::gate::{After, Level};
use crate::win::Windows;

impl Windows {
    /// x64 から呼んだ両方の幅の関数の中なら、単精度の小数の答え `bits` を x64 の XMM0 に置いて `true` (32 ビットの x87 のスタックには積まない)。
    ///
    /// # 契約
    /// - 後: x64 から呼んだ両方の幅の関数の中なら XMM0 の下の 32 ビットが `bits` で上は 0。他は何も変えず `false` @test(sake::guests x64dwmonitor::the_default_host_matches_windows)
    pub(in crate::win) fn single_to_wide(&mut self, thread: ThreadId, bits: u32) -> bool {
        match self.win64.tasks.as_mut().and_then(|tasks| tasks.get_mut(&thread)) {
            Some(WideTask { cpu, levels, .. }) if matches!(levels.last(), Some(Level::Flat { after: After::PortableRow(_), .. })) => {
                cpu.set_xmm(XmmReg::from_bits(0), u128::from(bits));
                true
            }
            _ => false,
        }
    }
}
