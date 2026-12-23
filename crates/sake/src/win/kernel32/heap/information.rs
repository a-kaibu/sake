//! ヒープの情報を置く kernel32 の `HeapSetInformation`。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::{Ctx, FromArg};
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;

use super::check;

/// ヒープの情報の関数。
pub static APIS: [Api; 1] = [api!(Kernel32, "HeapSetInformation", heap_set_information)];

/// HeapSetInformation の情報の種類 (HEAP_INFORMATION_CLASS)。
#[derive(Clone, Copy)]
enum HeapClass {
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
    /// 篩型で絞らない: 種類の番号はゲストの値で、u32 の全ての値をとる
    #[flux_rs::sig(fn(u32) -> HeapClass)]
    fn from_arg(raw: u32) -> Self {
        match raw {
            0 => HeapClass::Compatibility,
            1 => HeapClass::Termination,
            3 => HeapClass::Optimize,
            _ => HeapClass::Other,
        }
    }
}

/// ゲストが渡した情報の置き場のバイト数。
#[derive(Clone, Copy)]
struct InfoLength(u32);

impl FromArg for InfoLength {
    /// 篩型で絞らない: 長さはゲストの値で、u32 の全ての値をとる
    #[flux_rs::sig(fn(u32) -> InfoLength)]
    fn from_arg(raw: u32) -> Self {
        InfoLength(raw)
    }
}
/// 低断片化ヒープ (HeapCompatibilityInformation の値で受け付ける唯一のもの)。
const LOW_FRAGMENTATION: u32 = 2;

/// ヒープの情報を置く。Windows 実機で測った答え (guest/sysmisc.golden の heap.*):
/// HeapCompatibilityInformation は長さが 4 未満なら ERROR_INSUFFICIENT_BUFFER、値が 2 (低断片化) なら TRUE、
/// 他の値は ERROR_GEN_FAILURE。値の置き場が読めなければアクセス違反の例外。HeapEnableTerminationOnCorruption は
/// ヒープと値に関わらず TRUE。HeapOptimizeResources は値の置き場が NULL なら (ヒープに関わらず) ERROR_INVALID_PARAMETER。
/// 他の種類は TRUE。sake のヒープは低断片化の切り替えで確保の答えを変えない。
///
/// # 契約
/// - 拒む: HeapEnableTerminationOnCorruption・HeapOptimizeResources 以外で [`check`] の拒むヒープ、HeapOptimizeResources の NULL でない値の置き場 (Windows で測っていない) は `End`
/// - 後: 上の答え。成功は最後のエラーを変えない @test(sake::guests sysmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn heap_set_information(ctx: &mut Ctx<'_, '_, Kernel32>, (heap, kind, info, InfoLength(length)): (Va, HeapClass, Va, InfoLength)) -> Result<Reply, End> {
    const API: &str = "HeapSetInformation";
    let after = match information_step(kind, info.get(), length) {
        Step::Done(answer) => return Ok(Reply::Return(answer)),
        Step::Fail(error) => return ctx.fail(error, FALSE),
        Step::Unmeasured => return Err(unsupported(API, Kernel32Case::HeapOptimizeWithInformation)),
        Step::Heap(after) => after,
    };
    check(ctx, API, heap.get(), 0)?;
    match after {
        AfterHeap::Done => Ok(Reply::Return(TRUE)),
        AfterHeap::TooShort => ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE),
        AfterHeap::ReadValue => {
            let value = match ctx.read_or_raise::<u32>(info)? {
                Ok(value) => value,
                Err(reply) => return Ok(reply),
            };
            match compatibility_answer(value) {
                None => Ok(Reply::Return(TRUE)),
                Some(error) => ctx.fail(error, FALSE),
            }
        }
    }
}

/// HeapSetInformation の最初の決め方 (ヒープを確かめる前)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// ヒープに関わらずこの BOOL を返す。
    Done(u32),
    /// ヒープに関わらずこのエラーで FALSE。
    Fail(WinError),
    /// Windows で測っていない使い方。
    Unmeasured,
    /// ヒープを確かめてから続ける。
    Heap(AfterHeap),
}

/// ヒープを確かめた後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AfterHeap {
    /// TRUE を返す。
    Done,
    /// 置き場が 4 バイトより短い (ERROR_INSUFFICIENT_BUFFER)。
    TooShort,
    /// 置き場の値を読んで [`compatibility_answer`] で決める。
    ReadValue,
}

/// 種類・値の置き場・長さからの最初の決め方 (上の測った答え)。
///
/// # 契約
/// - 後: HeapEnableTerminationOnCorruption は TRUE、HeapOptimizeResources は置き場が NULL なら INVALID_PARAMETER で他は測っていない、HeapCompatibilityInformation はヒープの後に長さ 4 未満なら短い・他は値を読む、他の種類はヒープの後に TRUE @kani(heap_set_information_steps)
///
/// 篩型で絞らない: 置き場の番地と長さはゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(HeapClass, u32, u32) -> Step)]
const fn information_step(kind: HeapClass, info: u32, length: u32) -> Step {
    match kind {
        HeapClass::Termination => Step::Done(TRUE),
        HeapClass::Optimize => if info == 0 { Step::Fail(WinError::INVALID_PARAMETER) } else { Step::Unmeasured },
        HeapClass::Compatibility => Step::Heap(if length < 4 { AfterHeap::TooShort } else { AfterHeap::ReadValue }),
        HeapClass::Other => Step::Heap(AfterHeap::Done),
    }
}

/// HeapCompatibilityInformation の値の答え。
///
/// # 契約
/// - 拒む: なし
/// - 後: 2 (低断片化) なら `None` (TRUE)、他は ERROR_GEN_FAILURE @kani(heap_set_information_steps)
///
/// 篩型で絞らない: 値はゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(u32) -> Option<WinError>)]
const fn compatibility_answer(value: u32) -> Option<WinError> {
    if value == LOW_FRAGMENTATION { None } else { Some(WinError::GEN_FAILURE) }
}

#[cfg(kani)]
mod proofs;
