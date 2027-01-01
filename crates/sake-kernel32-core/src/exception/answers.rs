//! ハンドラと未処理の例外の関数の答えの扱い (RtlDispatchException・RtlUnwind・__except の式)。

use super::block::Block;
use super::record::{EXCEPTION_NESTED_CALL, EXCEPTION_NONCONTINUABLE, EXCEPTION_STACK_INVALID, EXCEPTION_UNWIND, ExceptionRecord, STATUS_INVALID_DISPOSITION, STATUS_NONCONTINUABLE_EXCEPTION};
use crate::thread::frames::Clear;

/// ハンドラの答え (EXCEPTION_DISPOSITION)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Disposition {
    /// ExceptionContinueExecution (0)。
    ContinueExecution,
    /// ExceptionContinueSearch (1)。
    ContinueSearch,
    /// ExceptionNestedException (2)。
    Nested,
    /// ExceptionCollidedUnwind (3)。
    Collided,
    /// それ以外の値。
    Invalid,
}

impl Disposition {
    /// EAX の値の答え。
    pub(super) const fn of(value: u32) -> Disposition {
        match value {
            0 => Disposition::ContinueExecution,
            1 => Disposition::ContinueSearch,
            2 => Disposition::Nested,
            3 => Disposition::Collided,
            _ => Disposition::Invalid,
        }
    }

    /// 答えの EAX の値 (知らない答えは無いので、続きの番号)。
    pub(super) const fn value(self) -> u32 {
        match self {
            Disposition::ContinueExecution => 0,
            Disposition::ContinueSearch => 1,
            Disposition::Nested => 2,
            Disposition::Collided => 3,
            Disposition::Invalid => 4,
        }
    }
}

/// ハンドラの答えの後。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Next {
    /// この登録 (次の登録) から探し続ける。
    Search(u32),
    /// CONTEXT で続ける。
    Continue,
    /// どの登録も処理しない。
    Unhandled,
    /// この番号の例外 (続けられない、元の例外を指す) を上げる。
    Raise(u32),
}

/// ハンドラの答えを受けて、記録と配送の状態を変え、次を決める (RtlDispatchException の答えの扱い)。
/// `next` は答えた登録の次の登録。
///
/// # 契約
/// - 後: 答えた登録が入れ子の一番外なら入れ子の印を消す。続けるなら (続けられない例外は STATUS_NONCONTINUABLE_EXCEPTION)、探し続けるなら (スタックが壊れていれば未処理) 次の登録、入れ子なら印を立てて一番外の登録を覚えて次の登録、他の答えは STATUS_INVALID_DISPOSITION @test(sake::guests seh::the_default_host_matches_windows) @test(each_disposition_leads_where_windows_goes)
pub(super) const fn after_exception(block: &mut Block, record: &mut ExceptionRecord, disposition: Disposition, next: u32) -> Next {
    if block.nested == block.current {
        record.flags = Clear { flags: record.flags, mask: EXCEPTION_NESTED_CALL }.apply();
        block.nested = 0;
    }
    match disposition {
        Disposition::ContinueExecution if record.flags & EXCEPTION_NONCONTINUABLE != 0 => Next::Raise(STATUS_NONCONTINUABLE_EXCEPTION),
        Disposition::ContinueExecution => Next::Continue,
        Disposition::ContinueSearch if record.flags & EXCEPTION_STACK_INVALID != 0 => Next::Unhandled,
        Disposition::ContinueSearch => Next::Search(next),
        Disposition::Nested => {
            record.flags |= EXCEPTION_NESTED_CALL;
            if block.dispatcher > block.nested {
                block.nested = block.dispatcher;
            }
            Next::Search(next)
        }
        Disposition::Collided | Disposition::Invalid => Next::Raise(STATUS_INVALID_DISPOSITION),
    }
}

/// 巻き戻しのハンドラの答えの後に、連なりから外す登録 (衝突なら、衝突した巻き戻しが答えた登録)。
///
/// # 契約
/// - 拒む: 探し続ける・衝突以外の答えなら STATUS_INVALID_DISPOSITION
/// - 後: 探し続けるなら `current`、衝突なら `dispatcher` @test(each_disposition_leads_where_windows_goes)
pub(super) const fn after_unwind(disposition: Disposition, current: u32, dispatcher: u32) -> Result<u32, u32> {
    match disposition {
        Disposition::ContinueSearch => Ok(current),
        Disposition::Collided => Ok(dispatcher),
        Disposition::ContinueExecution | Disposition::Nested | Disposition::Invalid => Err(STATUS_INVALID_DISPOSITION),
    }
}

/// 未処理の例外の関数の答えの後。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    /// CONTEXT で続ける (EXCEPTION_CONTINUE_EXECUTION などの負の値)。
    Continue,
    /// 底まで巻き戻して終える (EXCEPTION_EXECUTE_HANDLER。EXCEPTION_CONTINUE_SEARCH も既定の扱いの後で同じ)。
    Final,
}

/// 未処理の例外の関数の答え `value` の後 (__except の式の値の扱い)。
///
/// # 契約
/// - 後: 負 (最上位のビットが 1) なら続け、他は底まで巻き戻して終える @test(each_disposition_leads_where_windows_goes)
pub(super) const fn verdict(value: u32) -> Verdict {
    if value & 0x8000_0000 != 0 { Verdict::Continue } else { Verdict::Final }
}

/// 入れ子の登録のハンドラ (Windows の RtlpExceptionHandler と RtlpUnwindHandler)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nested {
    /// 例外のハンドラを呼ぶ間に積む登録: 例外の配送には入れ子の答え、巻き戻しには探し続ける。
    Exception,
    /// 巻き戻しのハンドラを呼ぶ間に積む登録: 巻き戻しには衝突の答え、例外の配送には探し続ける。
    Unwind,
}

impl Nested {
    /// フラグ `flags` の記録への答えと、配送の文脈に書く登録 (呼んでいた登録 `establisher`)。
    ///
    /// # 契約
    /// - 後: 例外の登録は、巻き戻しなら探し続け、他は入れ子で `establisher`。巻き戻しの登録は、巻き戻しなら衝突で `establisher`、他は探し続ける @test(sake::guests seh::the_default_host_matches_windows)
    pub(super) const fn answer(self, flags: u32, establisher: u32) -> (Disposition, Option<u32>) {
        let unwinding = flags & EXCEPTION_UNWIND != 0;
        match (self, unwinding) {
            (Nested::Exception, false) => (Disposition::Nested, Some(establisher)),
            (Nested::Unwind, true) => (Disposition::Collided, Some(establisher)),
            (Nested::Exception, true) | (Nested::Unwind, false) => (Disposition::ContinueSearch, None),
        }
    }
}
