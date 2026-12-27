//! XMM に置く倍精度の引数と戻り値。

use sake_x64::{Cpu, XmmReg};

/// `at` 番目の倍精度の引数。XMM の番号の外は `None`。
pub(super) fn double(cpu: &Cpu, at: usize) -> Option<f64> {
    let register = XmmReg::ALL.get(at)?;
    let [a, b, c, d, e, f, g, h, ..] = cpu.xmm(*register).to_le_bytes();
    Some(f64::from_le_bytes([a, b, c, d, e, f, g, h]))
}

/// 倍精度の戻り値を XMM0 に置く。
pub(super) fn set_double(cpu: &mut Cpu, bits: u64) -> Option<()> {
    let register = XmmReg::ALL.first()?;
    cpu.set_xmm(*register, u128::from(bits));
    Some(())
}
