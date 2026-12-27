//! 利用側の問い合わせ。

use sake_kernel32_core::clock::calendar;
use sake_kernel32_core::clock::calls::PERFORMANCE_FREQUENCY;
use sake_winapi::args::{Handle, Number, TextIn, Wide};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt};

use super::{Perf, refusal};
use crate::cases::PerfCase;

/// ERROR_INVALID_PARAMETER。
const INVALID: u32 = 87;
/// ERROR_NOT_ENOUGH_MEMORY。
const NO_MEMORY: u32 = 8;
/// ERROR_WMI_GUID_NOT_FOUND。
const NO_SUCH_SET: u32 = 4200;
/// PERF_COUNTER_IDENTIFIER の大きさ。
const IDENTIFIER: u32 = 40;
/// PERF_DATA_HEADER の大きさ。
const DATA: u32 = 48;

/// 利用側の関数の借りる状態。
pub struct Consuming<'a> {
    /// 性能カウンターの状態。
    pub perf: &'a mut Perf,
    /// 高分解能の時計の今の値。
    pub count: u64,
    /// 壁時計の今 (UTC の FILETIME)。
    pub utc: u64,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// PerfOpenQueryHandle(szMachine, &phQuery)。
///
/// # 契約
/// - 後: 書き戻し先が NULL なら ERROR_INVALID_PARAMETER、他は新しいハンドルを書いて 0 @test(a_query_opens_and_closes)
/// - 拒む: 他の機械の名前
///
/// # Errors
/// 触れられないか、ハンドルが尽きれば止まる。
pub fn open_query_handle(state: Consuming<'_>, (machine, out): (TextIn<Wide>, HandleOut)) -> Result<Answer, Halt> {
    let Consuming { perf, mut guest, .. } = state;
    if out.at().get() == 0 {
        return Ok(Answer::new(INVALID));
    }
    if machine.va().get() != 0 {
        return Err(refusal(PerfCase::RemoteMachine));
    }
    let handle = perf.handle().ok_or(Halt::Exhausted(kome::Resource::Objects))?;
    guest.write(out.at(), &out.encoded(handle))?;
    perf.queries.insert(handle);
    Ok(Answer::new(0))
}

/// PerfCloseQueryHandle(hQuery)。
///
/// # 契約
/// - 後: NULL は ERROR_INVALID_PARAMETER、開いた問い合わせは閉じて 0 @test(a_query_opens_and_closes)
/// - 拒む: 知らないハンドル
///
/// # Errors
/// 止まらない (拒むときを除く)。
pub fn close_query_handle(state: Consuming<'_>, (query,): (Handle,)) -> Result<Answer, Halt> {
    if query.0 == 0 {
        return Ok(Answer::new(INVALID));
    }
    if state.perf.queries.remove(&query.0) { Ok(Answer::new(0)) } else { Err(refusal(PerfCase::UnknownQuery)) }
}

/// 開いた問い合わせか。NULL は `false`。
fn opened(perf: &Perf, query: Handle) -> Result<bool, Halt> {
    if query.0 == 0 {
        return Ok(false);
    }
    if perf.queries.contains(&query.0) { Ok(true) } else { Err(refusal(PerfCase::UnknownQuery)) }
}

/// PerfAddCounters(hQuery, pCounters, cbCounters)。提供側の組は利用側から見えないので、どの指定にも
/// ERROR_WMI_GUID_NOT_FOUND の状態を書く。
///
/// # 契約
/// - 後: ハンドルか並びが NULL、大きさが一つの指定に足りないか、指定の Size が 40 未満か残りを超えるなら
///   ERROR_INVALID_PARAMETER。他は全ての指定に状態を書いて 0 @test(every_identifier_is_marked_missing)
///
/// # Errors
/// 触れられなければ [`Halt::Fault`]。
pub fn add_counters(state: Consuming<'_>, (query, counters, size): (Handle, Va, Number)) -> Result<Answer, Halt> {
    let Consuming { perf, mut guest, .. } = state;
    if !opened(perf, query)? || counters.get() == 0 || size.0 < IDENTIFIER {
        return Ok(Answer::new(INVALID));
    }
    let mut at: u32 = 0;
    while size.0.saturating_sub(at) >= IDENTIFIER {
        let entry = counters.get().wrapping_add(at);
        let length = u32::from_le_bytes(guest.read(Va::new(entry.wrapping_add(20)))?);
        if length < IDENTIFIER || length > size.0.saturating_sub(at) {
            return Ok(Answer::new(INVALID));
        }
        guest.write(Va::new(entry.wrapping_add(16)), &NO_SUCH_SET.to_le_bytes())?;
        at = at.saturating_add(length);
    }
    Ok(Answer::new(0))
}

/// PerfQueryCounterData(hQuery, pCounterBlock, cbCounterBlock, &pcbCounterBlockActual)。足せたカウンターは無いので見出しだけ。
///
/// # 契約
/// - 後: ハンドルか大きさの書き戻し先が NULL なら ERROR_INVALID_PARAMETER。大きさを書き、入れ物が無いか小さければ
///   ERROR_NOT_ENOUGH_MEMORY。他は見出しを書いて 0 @test(the_data_is_only_a_header)
///
/// # Errors
/// 触れられなければ [`Halt::Fault`]。
pub fn query_counter_data(state: Consuming<'_>, (query, data, size, needed): (Handle, Va, Number, Va)) -> Result<Answer, Halt> {
    let Consuming { perf, count, utc, mut guest } = state;
    if !opened(perf, query)? || needed.get() == 0 {
        return Ok(Answer::new(INVALID));
    }
    guest.write(needed, &DATA.to_le_bytes())?;
    if data.get() == 0 || size.0 < DATA {
        return Ok(Answer::new(NO_MEMORY));
    }
    let mut header = Vec::new();
    header.extend_from_slice(&DATA.to_le_bytes());
    header.extend_from_slice(&0u32.to_le_bytes());
    for value in [count, utc, PERFORMANCE_FREQUENCY] {
        header.extend_from_slice(&value.to_le_bytes());
    }
    header.extend_from_slice(&calendar(utc));
    guest.write(data, &header)?;
    Ok(Answer::new(0))
}
