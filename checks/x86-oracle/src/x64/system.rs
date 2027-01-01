//! OS が値を決める命令を、Linux の実行の統括と同じに終える。

use sake_x64::exec::SystemRequest;
use sake_x64::inst::DescriptorQuery;

use super::model::Model;
use super::*;

/// この CPU の Linux が、SGDT などを肩代わりするか (UMIP が無ければ CPU が本物の表の番地を書く)。
fn emulated() -> bool {
    static UMIP: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        std::fs::read_to_string("/proc/cpuinfo").unwrap().split_whitespace().any(|flag| flag == "umip")
    });
    *UMIP
}

/// 参照実行器の止まった要求 `request` を終え、実 CPU の止まり方として返す。肩代わりされた命令の後には一命令ごとのトラップが
/// 起きず、CPU は次の命令も進めるので、次に #GP になる HLT を置く。比べられないときは `None`。
pub(super) fn finish(cpu: &mut Cpu, model: &mut Model, page: &mut [u8], peer: Peer, request: SystemRequest) -> Option<Stop> {
    // 模型には記述子の表も Linux も無い。
    if peer.model() {
        return None;
    }
    match request {
        SystemRequest::Store(store) => {
            if !emulated() {
                return None;
            }
            if store.refused_by_linux() {
                return Some(Stop::Protection);
            }
            let value = store.what().linux_value();
            if let Some((at, len)) = store.memory() {
                // 書けなくなる所まで書き、失敗の番地はオペランドの先頭。
                for (offset, byte) in (0..u64::from(len)).zip(value.to_le_bytes()) {
                    if model.store(Addr64::new(at.wrapping_add(offset)), &[byte]).is_err() {
                        return Some(Stop::Page(at));
                    }
                }
            }
            cpu.finish_system_store(store, value);
            let next = CODE.offset(cpu.rip)?;
            model.0[0][next] = 0xF4;
            page[next] = 0xF4;
            Some(Stop::Protection)
        }
        SystemRequest::Query(request) => {
            // CPU の番号を限界に持つ記述子の限界は、試験の走る CPU で替わる。
            if request.query() == DescriptorQuery::Limit && request.selector() >> 3 == 15 {
                return None;
            }
            cpu.finish_descriptor_query(request, request.linux_answer()).is_none().then_some(Stop::Done)
        }
    }
}
