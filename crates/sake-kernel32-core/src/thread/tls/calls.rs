//! スレッドごとの記憶域の番号 (kernel32 の `TlsAlloc`・`TlsFree`)。
//!
//! Windows と同じく、番号は空いた最も小さいものを渡し、`TlsFree` は全てのスレッドのその番号の値を 0 にする
//! (guest/slots.golden)。値の読み書きはゲストのスレッド環境にある。

#[cfg(test)]
mod tests;

use kome::Resource;
use sake_winapi::args::Index;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use super::Slots;
use crate::word::{FALSE, TRUE};

/// 番号の関数の触る所。
pub trait SlotOwner {
    /// 使っている番号。
    fn slots(&mut self) -> &mut Slots;

    /// 全てのスレッドの番号 `index` の値を 0 にする (追加の欄の無いスレッドには欄を取らない)。
    ///
    /// # Errors
    /// スレッド環境へ書けない内部の障害。
    fn clear_everywhere(&mut self, index: u32) -> Result<(), Halt>;

    /// 呼んだスレッドの追加の欄 (全て 0) を取り、スレッド環境から指す。取れなければ何も変えず `Err(資源)`。
    ///
    /// # Errors
    /// スレッド環境へ書けない内部の障害。
    fn expand(&mut self) -> Result<Result<(), Resource>, Halt>;
}

/// `TlsAlloc` の失敗 (TLS_OUT_OF_INDEXES)。
const OUT_OF_INDEXES: u32 = 0xFFFF_FFFF;

/// `TlsAlloc()`: 使っていない一番小さい番号を使うことにして返す。
///
/// # 契約
/// - 後: 番号。無ければ ERROR_NOT_ENOUGH_MEMORY で TLS_OUT_OF_INDEXES @test(a_freed_index_comes_back) @test(sake::guests slots::the_default_host_matches_windows)
///
/// # Errors
/// なし (形を揃えるための型)。
pub fn tls_alloc(state: &mut dyn SlotOwner, (): ()) -> Result<Answer, Halt> {
    // 前に同じ番号を使ったスレッドの値は TlsFree が消した。
    Ok(match state.slots().take() {
        Some(index) => Answer::new(index),
        None => Answer::fail(WinError::NOT_ENOUGH_MEMORY, OUT_OF_INDEXES),
    })
}

/// `TlsFree(番号)`。
///
/// # 契約
/// - 後: 使っていない番号なら ERROR_INVALID_PARAMETER で FALSE。使っていれば放し、全てのスレッドのその番号の値を 0 にして TRUE @test(a_freed_index_comes_back) @test(sake::guests slots::the_default_host_matches_windows)
///
/// # Errors
/// 値を消せない内部の障害。
pub fn tls_free(state: &mut dyn SlotOwner, (index,): (Index,)) -> Result<Answer, Halt> {
    if !state.slots().free(index.0) {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    state.clear_everywhere(index.0)?;
    Ok(Answer::new(TRUE))
}

/// `TlsExpand()`: ゲストの TlsSetValue (sake の kernelbase.dll) が、このスレッドで初めて追加の番号 (64 から 1087) へ
/// 書く前に呼ぶ。欄を取ってスレッド環境の TlsExpansionSlots から指す (値はゲストが書く)。
///
/// # 契約
/// - 後: 呼んだスレッドの追加の欄を取って TRUE。取れなければ NOT_ENOUGH_MEMORY で FALSE @test(expansion_answers_by_memory) @test(sake::guests slots::the_default_host_matches_windows)
///
/// # Errors
/// スレッド環境へ書けない内部の障害。
pub fn tls_expand(state: &mut dyn SlotOwner, (): ()) -> Result<Answer, Halt> {
    Ok(match state.expand()? {
        Ok(()) => Answer::new(TRUE),
        Err(_) => Answer::fail(WinError::NOT_ENOUGH_MEMORY, FALSE),
    })
}
