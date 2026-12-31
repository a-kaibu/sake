//! x64 から呼んだ両方の幅の関数の、単精度の小数の引数と答え。

use kome::ThreadId;
use sake_x64::{Cpu, XmmReg};

use super::WideTask;
use super::gate::{After, INTEGER_ARGS, Level};
use crate::win::Windows;
use crate::win::portable::Class;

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

/// 初めの四つの引数の値のレジスタ。`classes` が小数の番は同じ番の XMM の下の 64 ビット、他は RCX・RDX・R8・R9。
///
/// # 契約
/// - 後: 上の通り @test(sake::guests x64dwmonitor::the_default_host_matches_windows)
pub(super) fn registers(cpu: &Cpu, classes: &[Class]) -> [u64; 4] {
    let mut values = INTEGER_ARGS.map(|reg| cpu.reg(reg));
    for ((number, value), class) in (0_u8..).zip(&mut values).zip(classes) {
        if matches!(class, Class::Single | Class::Double) {
            *value = sake_cpu::f80::low(cpu.xmm(XmmReg::from_bits(number)));
        }
    }
    values
}
