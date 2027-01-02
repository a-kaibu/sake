//! ヒープの情報を置く kernel32 の `HeapSetInformation`。
//!
//! Windows 実機で測った答え (guest/sysmisc.golden の heap.*): HeapCompatibilityInformation は長さが 4 未満なら
//! ERROR_INSUFFICIENT_BUFFER、値が 2 (低断片化) なら TRUE、他の値は ERROR_GEN_FAILURE。値の置き場が読めなければアクセス違反の
//! 例外。HeapEnableTerminationOnCorruption はヒープと値に関わらず TRUE。HeapOptimizeResources は値の置き場が NULL なら (ヒープに
//! 関わらず) ERROR_INVALID_PARAMETER。他の種類は TRUE。sake のヒープは低断片化の切り替えで確保の答えを変えない。

use sake_mem::guest::Va;
use sake_winapi::args::{FromArg, HeapHandle};
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::portable::ByteSize;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::{LOW_FRAGMENTATION, Target};
use super::entry::{ArenaOp, HeapSeat};
use crate::cases::Kernel32Case;

sake_core::cases! {
    /// `HeapQueryInformation` の扱わない使い方。
    QueryCase {
        Class = "HeapCompatibilityInformation の他の種類の HeapQueryInformation",
    }
}

/// HeapSetInformation の情報の種類 (HEAP_INFORMATION_CLASS)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeapClass {
    /// HeapCompatibilityInformation (0)。
    Compatibility,
    /// HeapEnableTerminationOnCorruption (1)。
    Termination,
    /// HeapOptimizeResources (3)。
    Optimize,
    /// 他の番号。
    Other,
}

impl FromArg for HeapClass {
    fn from_arg(raw: u32) -> Self {
        match raw {
            0 => HeapClass::Compatibility,
            1 => HeapClass::Termination,
            3 => HeapClass::Optimize,
            _ => HeapClass::Other,
        }
    }
}

sake_winapi::portable_low!(HeapClass);

/// 情報の関数の触る所。
pub trait Informing: HeapSeat {
    /// 呼んだプロセスのメモリ。
    fn guest(&mut self) -> Guest<'_>;
}

/// `HeapSetInformation(ヒープ, 種類, 値の置き場, 長さ)`。
///
/// # 契約
/// - 拒む: HeapEnableTerminationOnCorruption・HeapOptimizeResources 以外で ヒープでないハンドル、HeapOptimizeResources の NULL でない値の置き場 (Windows で測っていない) は扱わない使い方
/// - 後: 上の答え。成功は最後のエラーを変えない @test(each_kind_answers_as_measured) @test(sake::guests sysmisc::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn heap_set_information(seat: &mut dyn Informing, (heap, kind, info, length): (HeapHandle, HeapClass, Va, ByteSize)) -> Result<Answer, Halt> {
    match kind {
        HeapClass::Termination => return Ok(Answer::new(TRUE)),
        HeapClass::Optimize if info.get() == 0 => return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)),
        HeapClass::Optimize => return Err(Halt::Refused(Kernel32Case::HeapOptimizeWithInformation.into())),
        HeapClass::Compatibility | HeapClass::Other => {}
    }
    seat.arena(Target { heap: heap.0, flags: 0 }, ArenaOp::Check)?;
    if kind == HeapClass::Other {
        return Ok(Answer::new(TRUE));
    }
    if length.0 < 4 {
        return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, FALSE));
    }
    let value = u32::from_le_bytes(seat.guest().read(info)?);
    if value != LOW_FRAGMENTATION {
        return Ok(Answer::fail(WinError::GEN_FAILURE, FALSE));
    }
    let able = seat.arena(Target { heap: heap.0, flags: 0 }, ArenaOp::Fragment)?.value;
    Ok(if able == FALSE { Answer::fail(WinError::INVALID_PARAMETER, FALSE) } else { Answer::new(TRUE) })
}

/// `HeapQueryInformation(ヒープ, 種類, 値の置き場, 長さ, 要る長さの置き場)`。
///
/// # 契約
/// - 拒む: HeapCompatibilityInformation の他の種類は扱わない使い方。読み書きできない番地はアクセス違反
/// - 後: 要る長さの置き場が NULL でなければ 4 を書く。長さが 4 未満なら値は書かず FALSE と ERROR_INSUFFICIENT_BUFFER、他はヒープの値を書いて TRUE @test(a_query_tells_the_fragmentation) @test(sake::guests miscq::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn heap_query_information(seat: &mut dyn Informing, (heap, kind, info, length, needed): (HeapHandle, HeapClass, Va, ByteSize, Va)) -> Result<Answer, Halt> {
    if kind != HeapClass::Compatibility {
        return Err(Halt::Refused(QueryCase::Class.into()));
    }
    let value = seat.arena(Target { heap: heap.0, flags: 0 }, ArenaOp::Compatibility)?.value;
    if needed.get() != 0 {
        seat.guest().write(needed, &4_u32.to_le_bytes())?;
    }
    if length.0 < 4 {
        return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, FALSE));
    }
    seat.guest().write(info, &value.to_le_bytes())?;
    Ok(Answer::new(TRUE))
}
