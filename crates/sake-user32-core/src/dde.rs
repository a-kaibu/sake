//! DDEML の実体、文字列ハンドル、サービス名の登録。
//!
//! 文字列ハンドルは、kernel32 のアトムと同じ表の番号 (大文字と小文字を区別せず、参照の数を持つ)。どの実体からも同じ番号で、
//! 実体を終わらせても残る (guest/dde4.golden)。同じプロセスの他の実体が答える会話は扱わない。

pub mod calls;
#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_kernel32_core::atoms::Atoms;
use sake_ordered::{BTreeMap, BTreeSet};
use sake_save::Save;

/// DMLERR_INVALIDPARAMETER。
pub const INVALID_PARAMETER: u32 = 0x4006;
/// DMLERR_NO_CONV_ESTABLISHED。
pub const NO_CONVERSATION: u32 = 0x400A;

/// `DdeInitialize` で作った実体。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Instance {
    /// 作ったスレッド。
    thread: ThreadId,
    /// DdeGetLastError がまだ読んでいないエラー。
    error: u32,
    /// コールバックを渡したか。
    callback: bool,
}

/// DDEML の状態。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Dde {
    /// 文字列ハンドルの表。
    strings: Atoms,
    /// 生きている実体。
    instances: BTreeMap<u32, Instance>,
    /// 最後に作った実体の番号。
    last: u32,
    /// DdeNameService で登録した (実体, 名前のハンドル)。
    names: BTreeSet<(u32, u32)>,
}
