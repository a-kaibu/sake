//! 頁に見えている実体の部分をたどる (kome とプロセスだけを借りる)。

use kome::{BackingId, Kernel, ProcessId};
use sake_guestmem::PAGE_BITS;

use super::PAGE_LAST;

/// `process` の頁 `page` に見えている実体の部分を (実体、実体の中の位置、バイト数) で順に `each` へ渡す
/// ([`Memory`] の借りと別に呼べるように、kome とプロセスだけを借りる)。
///
/// # 契約
/// - 拒む: kome がこのプロセスを知らなければそれ
/// - 後: 頁に見えている実体の部分を、アドレスの順に (実体、実体の中の位置、バイト数) で `each` へ渡した
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 頁はどの値でも (表を辿るだけ)
#[flux_rs::spec(fn<F>(&Kernel, ProcessId, u32, F) -> Result<(), kome::Error>)]
pub(super) fn pieces_of<F: FnMut(BackingId, u64, u64)>(kernel: &Kernel, process: ProcessId, page: u32, mut each: F) -> Result<(), kome::Error> {
    let first = u64::from(page) << PAGE_BITS;
    let last = first.saturating_add(PAGE_LAST);
    let mut at = first;
    while at <= last {
        let next = kernel.next_mapping(process, kome::GuestAddr::new(at))?;
        let Some(mapping) = next.filter(|mapping| mapping.range().start().get() <= last) else { break };
        let start = mapping.range().start().get().max(at);
        let end = mapping.range().last().get().min(last);
        if let kome::MapSource::Backing { backing, offset } = mapping.source() {
            let skipped = start.saturating_sub(mapping.range().start().get());
            each(backing, offset.get().saturating_add(skipped), end.saturating_sub(start).saturating_add(1));
        }
        at = end.saturating_add(1);
    }
    Ok(())
}
