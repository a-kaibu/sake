//! 初めて待たれたセクションの記録 (RTL_CRITICAL_SECTION_DEBUG) をゲストのメモリに書き、削除で外す。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;
use sake_winapi::word::Word;

use super::{Criticals, read_u32};
use crate::cases::Kernel32Case;
use crate::critical::{NO_DEBUG_INFO_FLAG, contended_spin};
use crate::critical::shape::{Links, RecordAt, Shape};

/// `at` の番地の幅の語を読む。
fn read_word(guest: &mut Guest<'_>, word: Word, at: Va) -> Result<u64, Halt> {
    match word {
        Word::Narrow => read_u32(guest, at).map(u64::from),
        Word::Wide => guest.read(at).map(u64::from_le_bytes),
    }
}

/// `at` に番地の幅の語 `value` を書く。
fn write_word(guest: &mut Guest<'_>, word: Word, at: Va, value: u32) -> Result<(), Halt> {
    match word {
        Word::Narrow => guest.write(at, &value.to_le_bytes()),
        Word::Wide => guest.write(at, &u64::from(value).to_le_bytes()),
    }
}

/// 記録 `address` を記録をつなぐ列から外し、0 で埋める (削除が記録を置き場へ返す前)。
pub(super) fn unlink(guest: &mut Guest<'_>, shape: Shape, address: u32) -> Result<(), Halt> {
    let links = shape.record_at(address).links;
    let flink = read_u32(guest, Va::new(links))?;
    let blink = read_u32(guest, Va::new(shape.blink_at(links)))?;
    write_word(guest, shape.word(), Va::new(blink), flink)?;
    write_word(guest, shape.word(), Va::new(shape.blink_at(flink)), blink)?;
    guest.write(Va::new(address), &shape.cleared())
}

/// 記録の置き場をシステムの範囲に取り、記録をつなぐ列の頭を空の列 (頭が自分を指す) にする
/// (利用者の範囲の確保の並びを変えない。Windows も ntdll の中の静的な記録から使う)。
fn pool(state: &mut dyn Criticals, shape: Shape) -> Result<u32, Halt> {
    let base = state.system_block(shape.pool().bytes())?;
    let head = base.get();
    write_word(&mut state.guest(), shape.word(), base, head)?;
    write_word(&mut state.guest(), shape.word(), Va::new(shape.blink_at(head)), head)?;
    state.critical().records.place(head);
    Ok(head)
}

/// スレッドが待つ前に、Windows と同じく記録と SpinCount を書く: 初めて待つなら置き場から記録を取って
/// 記録をつなぐ列の終わりに加え (ContentionCount 1)、DebugInfo をその記録に向ける。記録があれば ContentionCount を
/// 一つ足す。記録を作らない印があれば記録も DebugInfo もそのまま。SpinCount は [`contended_spin`]
/// (guest/csreinit.golden の contended・contended2、guest/spinzero.golden)。
pub(super) fn note(state: &mut dyn Criticals, cs: u32, record: Option<u32>) -> Result<(), Halt> {
    let shape = Shape::of(state.width());
    let section = Va::new(cs);
    let spin_at = Va::new(shape.section_at(cs).spin_count);
    let debug_info = read_word(&mut state.guest(), shape.word(), section)?;
    let spin = read_u32(&mut state.guest(), spin_at)?;
    let next = contended_spin(spin);
    if debug_info != record.map(u64::from).absent(Absent::Omitted, shape.word().ones()) {
        return Err(Halt::Refused(Kernel32Case::ForeignSectionFields.into()));
    }
    if spin & NO_DEBUG_INFO_FLAG != 0 {
        return state.guest().write(spin_at, &next.to_le_bytes());
    }
    let Some(address) = record else {
        let pool = match state.critical().records.pool() {
            Some(pool) => pool,
            None => pool(state, shape)?,
        };
        let address = state.critical().records.take(shape.pool()).ok_or(Halt::Refused(Kernel32Case::ContendedSectionRecordsFull.into()))?;
        if let Some(entry) = state.critical().sections.get_mut(&cs) {
            entry.record = Some(address);
        }
        let mut guest = state.guest();
        let RecordAt { links, .. } = shape.record_at(address);
        let tail = read_u32(&mut guest, Va::new(shape.blink_at(pool)))?;
        guest.write(Va::new(address), &shape.record(cs, Links { flink: pool, blink: tail }))?;
        write_word(&mut guest, shape.word(), Va::new(tail), links)?;
        write_word(&mut guest, shape.word(), Va::new(shape.blink_at(pool)), links)?;
        write_word(&mut guest, shape.word(), section, address)?;
        return guest.write(spin_at, &next.to_le_bytes());
    };
    let mut guest = state.guest();
    let contentions = Va::new(shape.record_at(address).contentions);
    let count = read_u32(&mut guest, contentions)?;
    guest.write(contentions, &count.wrapping_add(1).to_le_bytes())?;
    guest.write(spin_at, &next.to_le_bytes())
}
