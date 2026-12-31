//! 仮想メモリの関数 (kernel32 の `VirtualAlloc`・`VirtualFree`・`VirtualQuery`・`VirtualProtect`) と命令のキャッシュ
//! (`FlushInstructionCache`) の入口。確保の規則は [`super::calls`]、ここは引数の検査の順と出力先の扱い。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_winapi::args::{DataLength, Handle, Number, Protection};
use sake_winapi::error::{Side, WinError};
use sake_winapi::guest::{Guest, OrFault, Va};
use sake_winapi::portable::ByteSize;
use sake_winapi::step::{Answer, Halt};

use super::calls::{Asked, Unprotected};
use super::query::BasicInfo;
use crate::word::{FALSE, TRUE};

/// 仮想メモリの関数の触る所。
pub trait VirtualMemory {
    /// 確保か予約する。
    ///
    /// # Errors
    /// 扱わない使い方と内部の障害。
    fn alloc(&mut self, asked: Asked) -> Result<Result<u32, WinError>, Halt>;

    /// `addr` から `size` バイトを `kind` で解放する。
    ///
    /// # Errors
    /// 扱わない使い方と内部の障害。
    fn free(&mut self, addr: Va, size: u32, kind: u32) -> Result<Result<(), WinError>, Halt>;

    /// `addr` のページから、状態と権限が同じページの並びを答える。
    ///
    /// # Errors
    /// 扱わない使い方と内部の障害。
    fn query(&mut self, addr: u32) -> Result<Result<BasicInfo, WinError>, Halt>;

    /// 権限を変え、変える前の先頭のページの権限を答える。
    ///
    /// # Errors
    /// 扱わない使い方と内部の障害。
    fn protect(&mut self, addr: Va, size: u32, protect: u32) -> Result<Result<u32, Unprotected>, Halt>;

    /// 呼んだプロセスのメモリ。
    fn guest(&mut self) -> Guest<'_>;
}

/// FlushInstructionCache の答え。
///
/// # 契約
/// - 後: どの引数でも TRUE @test(sake::guests flushic::the_default_host_matches_windows) @kani(flush_instruction_cache_true)
const fn flush_answer(_process: u32, _base: u32, _size: u32) -> u32 {
    TRUE
}

/// `FlushInstructionCache(プロセス, 番地, 大きさ)`。
///
/// # 契約
/// - 後: どのプロセスのハンドル (NULL・でたらめな値・スレッドの擬似ハンドルも) と範囲 (割り当てていない番地・大きな長さも) でも TRUE。最後のエラーは変えない (Windows 実機 guest/flushic.golden)。翻訳した命令は書き込みの見張りが捨てるので、ここで捨てるものは無い @test(sake::guests flushic::the_default_host_matches_windows) @test(a_query_is_refused_or_written)
///
/// # Errors
/// 止まらない。
pub fn flush_instruction_cache(_: &mut dyn VirtualMemory, (process, base, size): (Handle, Va, DataLength)) -> Result<Answer, Halt> {
    Ok(Answer::new(flush_answer(process.0, base.get(), size.0)))
}

/// `VirtualAlloc(番地, 大きさ, 種類, 権限)`。
///
/// # 契約
/// - 拒む: 確保の扱わない使い方 ([`super::calls`])
/// - 後: 確保か予約した場所。できなければ最後のエラーを付けて 0 @test(sake::guests vquery::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn virtual_alloc(state: &mut dyn VirtualMemory, (addr, size, kind, protect): (Va, ByteSize, Number, Protection)) -> Result<Answer, Halt> {
    Ok(match state.alloc(Asked { addr: addr.get(), size: size.0, kind: kind.0, protect: protect.0 })? {
        Ok(base) => Answer::new(base),
        Err(error) => Answer::fail(error, 0),
    })
}

/// `VirtualFree(番地, 大きさ, 種類)`。
///
/// # 契約
/// - 拒む: 解放の扱わない使い方 ([`super::calls`])
/// - 後: 解放して TRUE。できなければ最後のエラーを付けて FALSE @test(sake::guests vquery::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn virtual_free(state: &mut dyn VirtualMemory, (addr, size, kind): (Va, ByteSize, Number)) -> Result<Answer, Halt> {
    Ok(match state.free(addr, size.0, kind.0)? {
        Ok(()) => Answer::new(TRUE),
        Err(error) => Answer::fail(error, FALSE),
    })
}

/// `VirtualQuery(番地, 受け取り先, 長さ)`。
///
/// # 契約
/// - 拒む: Windows と形の違う確保やイメージの書き込めるページを問う
/// - 後: 長さが構造体より短ければ BAD_LENGTH、利用者の範囲の外なら INVALID_PARAMETER、NULL でない書けない受け取り先なら NOACCESS (見張りのページなら見張りを外して GUARD_PAGE_VIOLATION。guest/guard.golden の api_out) を付けて 0。そうでなければ答えを (NULL なら書かずに) 28 (最後のエラーは変えない) @test(a_query_is_refused_or_written) @test(sake::guests vquery::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn virtual_query(state: &mut dyn VirtualMemory, (addr, info, length): (Va, Va, DataLength)) -> Result<Answer, Halt> {
    if length.0 < BasicInfo::LEN {
        return Ok(Answer::fail(WinError::BAD_LENGTH, 0));
    }
    let answer = match state.query(addr.get())? {
        Ok(answer) => answer,
        Err(error) => return Ok(Answer::fail(error, 0)),
    };
    // NULL の受け取り先は、何も書かずに成功する (guest/vquery.golden の buffer.null)。
    if info.get() != 0
        && let Err(fault) = state.guest().write(info, &answer.bytes()).or_fault()?
    {
        return Ok(Answer::fail(WinError::of_buffer(fault, Side::Out), 0));
    }
    Ok(Answer::new(BasicInfo::LEN))
}

/// `VirtualProtect(番地, 大きさ, 権限, 前の権限の受け取り先)`。
///
/// # 契約
/// - 拒む: 権限を変える途中やメモリの操作の失敗
/// - 後: 前の権限の受け取り先に書けなければ何も変えずに NOACCESS で FALSE (guest/vprotimg.golden の bad.null_old)。そうでなければ権限を変えて受け取り先に前の権限を書き TRUE。できなければ最後のエラーを付けて FALSE @test(sake::guests vquery::the_default_host_matches_windows) @test(sake::guests vprotimg::the_default_host_matches_windows)
/// - 失敗: 変えうる メモリ — 権限を変える途中で止まる
///
/// # Errors
/// 上の拒むもの。
pub fn virtual_protect(state: &mut dyn VirtualMemory, (addr, size, protect, old): (Va, ByteSize, Protection, Va)) -> Result<Answer, Halt> {
    if let Err(fault) = state.guest().writable(old, 4).or_fault()? {
        return Ok(Answer::fail(WinError::of_buffer(fault, Side::Out), FALSE));
    }
    // 実機は失敗でも受け取り先へ書く (書く値は vm が決める)。
    let (answer, before) = match state.protect(addr, size.0, protect.0)? {
        Ok(before) => (Answer::new(TRUE), before),
        Err((error, reported)) => (Answer::fail(error, FALSE), reported),
    };
    state.guest().write(old, &before.to_le_bytes())?;
    Ok(answer)
}
