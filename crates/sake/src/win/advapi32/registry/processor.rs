//! HKEY_LOCAL_MACHINE\HARDWARE\DESCRIPTION\System\CentralProcessor\0 (一つ目の CPU の説明)。
//!
//! Windows は起動のときに CPUID の答えを値にする (guest/cpukey.golden): VendorIdentifier は番号 0 の製造者の名前、ProcessorNameString は
//! 番号 0x80000002 から 0x80000004 の名前で、CPU の名乗る名前とちょうど同じ。

use super::tree::{Data, KeyId, Known, Registry, TextKind, Value, units};
use sake_cpu::exec::cpuid::leaf;

/// 名前を名乗る CPU の、拡張の最大の番号の下限。
const NAMED: u32 = 0x8000_0004;
/// 名乗らない名前の値。
const NAMELESS: [&str; 1] = ["ProcessorNameString"];

// sake の CPU は名前を名乗らないので、値も無い。名乗るようにしたら、ここで値を足すまでコンパイルできない。
const _: () = assert!(leaf(0x8000_0000)[0] < NAMED);

/// 予め決まったキー `machine` の下に、一つ目の CPU のキーを足す。
///
/// # 契約
/// - 前: `machine` に HARDWARE の子は無い @caller
/// - 後: 製造者の名前の値と、名前の値の無いことだけを知っているキー @test(sake::guests cpukey::the_default_host_matches_windows)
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
        node.absent = &NAMELESS;
        node.values.push(Value { name: units("VendorIdentifier"), data: Data::Text(TextKind::Plain, vendor) });
    }
}
