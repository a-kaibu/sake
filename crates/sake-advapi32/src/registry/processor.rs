//! HKEY_LOCAL_MACHINE\HARDWARE\DESCRIPTION\System\CentralProcessor\0 (一つ目の CPU の説明)。
//!
//! Windows は起動のときに CPUID の答えを値にする (guest/cpukey.golden): VendorIdentifier は番号 0 の製造者の名前、ProcessorNameString は
//! 番号 0x80000002 から 0x80000004 の名前で、CPU の名乗る名前とちょうど同じ。~MHz は RDTSC の刻みの速さ。

use sake::win::handles::key::KeyId;
use super::values::REG_DWORD;
use super::tree::{Data, Known, Registry, TextKind, Value, units};
use sake::win::calls::TIME_STAMP_HZ;
use sake_cpu::exec::cpuid::{NAME, leaf};

/// プロセッサーの周波数 (MHz)。
const MEGAHERTZ: u64 = TIME_STAMP_HZ / 1_000_000;

/// 予め決まったキー `machine` の下に、一つ目の CPU のキーを足す。
///
/// # 契約
/// - 前: `machine` に HARDWARE の子は無い @caller
/// - 後: 製造者の名前と CPU の名前と速さの値を知っているキー @test(sake::guests cpukey::the_default_host_matches_windows)
/// - 変える: registry
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&mut Registry, KeyId))]
pub(super) fn add(registry: &mut Registry, machine: KeyId) {
    let mut at = machine;
    for name in ["HARDWARE", "DESCRIPTION", "System", "CentralProcessor", "0"] {
        at = registry.add(at, &units(name), Known::Partial);
    }
    let [_, first, third, second] = leaf(0);
    let vendor = [first, second, third].iter().flat_map(|word| word.to_le_bytes()).map(u16::from).collect();
    if let Some(node) = registry.node_mut(at) {
        let name = NAME.iter().map_while(|byte| (*byte != 0).then(|| u16::from(*byte))).collect();
        for (label, text) in [("VendorIdentifier", vendor), ("ProcessorNameString", name)] {
            node.values.push(Value { name: units(label), data: Data::Text(TextKind::Plain, text) });
        }
        let [a, b, c, d, ..] = MEGAHERTZ.to_le_bytes();
        node.values.push(Value { name: units("~MHz"), data: Data::Bytes(REG_DWORD, vec![a, b, c, d]) });
    }
}
