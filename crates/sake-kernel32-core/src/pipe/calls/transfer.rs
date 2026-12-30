//! パイプの端の ReadFile・WriteFile・FlushFileBuffers。

use sake_num::Clamped as _;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use crate::error::{Side, WinError};
use crate::notice::{self, Area};
use crate::sync::EndKey;

use super::super::codes::NO_DATA;
use super::super::link::{Stage, Work};
use super::super::rights::Rights;
use super::super::table::types::Outs;
use super::{Calls, Stepped, issued, refused, start};

/// 読み書きの呼び出し。
#[derive(Clone, Copy, Debug)]
pub struct Transfer {
    /// 端。
    pub end: EndKey,
    /// 読み出しか。
    pub reading: bool,
    /// ゲストのバッファ。
    pub buffer: Va,
    /// バッファの長さ。
    pub len: u32,
    /// 転送量を書く所 (0 なら書かない)。
    pub count: Va,
    /// OVERLAPPED。
    pub area: Option<Area>,
}

/// パイプの端の ReadFile (`reading`) か WriteFile。転送量は呼び出し元が 0 に、`area` の Internal は STATUS_PENDING にしてある。
///
/// # Errors
///
/// [`start`] の拒むもの。
///
/// # 契約
/// - 後: 違う端は ERROR_ACCESS_DENIED、イベントでないハンドルは ERROR_INVALID_HANDLE、OVERLAPPED の扱えない位置は ERROR_INVALID_PARAMETER、読む端の無い書き込みは ERROR_NO_DATA、触れないバッファはその誤りで FALSE。他は [`start`] の返事 (位置は見ない) @test(a_transfer_needs_the_right_end_and_a_touchable_buffer)
/// - 順序: 端 → 読む先のバッファ → イベント → 位置 → 読む端の有無 → 書く中身
pub fn transfer<N: PartialEq + Clone, S: Calls<N> + ?Sized>(state: &mut S, Transfer { end, reading, buffer, len, count, area }: Transfer) -> Stepped {
    if !state.pipes().rights(end).map_err(Halt::Broken)?.has(if reading { Rights::READ } else { Rights::WRITE }) {
        return refused(WinError::ACCESS_DENIED);
    }
    let size = usize::clamped(len);
    if reading {
        match state.writable(buffer, size) {
            Ok(()) => {}
            Err(Halt::Fault(fault)) => return refused(WinError::of_buffer(fault, Side::Out)),
            Err(halt @ (Halt::Refused(_) | Halt::Exhausted(_) | Halt::Storage(_) | Halt::Broken(_))) => return Err(halt),
        }
    }
    let notice = match notice::placed(state, area, reading)? {
        Ok(notice) => notice,
        Err(error) => return refused(error),
    };
    if reading {
        return start(state, end, Work::Read(size), Outs::Read { buffer, count }, notice);
    }
    if state.pipes().joined(end).is_some_and(|(_, _, pipe)| pipe.link.stage() == Stage::Closing) {
        return refused(NO_DATA);
    }
    // 非同期の端の合図は、書く中身を読めなくても下りる (guest/npasync.golden の buffer.write)。
    if notice.is_some() {
        issued(state, end)?;
    }
    let bytes = match state.bytes(buffer, size) {
        Ok(bytes) => bytes,
        Err(Halt::Fault(fault)) => return refused(WinError::of_buffer(fault, Side::Caught)),
        Err(halt @ (Halt::Refused(_) | Halt::Exhausted(_) | Halt::Storage(_) | Halt::Broken(_))) => return Err(halt),
    };
    start(state, end, Work::Write(bytes), Outs::Write { count }, notice)
}

/// パイプの端 `end` の FlushFileBuffers。
///
/// # Errors
///
/// [`start`] の拒むもの。
///
/// # 契約
/// - 後: 書く端なら、書いたものが全て読まれるまで待って TRUE。読む端は ERROR_ACCESS_DENIED で FALSE @test(a_transfer_needs_the_right_end_and_a_touchable_buffer)
pub fn flush<N: PartialEq + Clone, S: Calls<N> + ?Sized>(state: &mut S, end: EndKey) -> Stepped {
    if !state.pipes().rights(end).map_err(Halt::Broken)?.has(Rights::WRITE) {
        return refused(WinError::ACCESS_DENIED);
    }
    start(state, end, Work::Flush, Outs::Nothing, None)
}
