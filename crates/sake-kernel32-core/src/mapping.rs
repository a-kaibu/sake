//! 名前の付いた共有メモリ (CreateFileMapping・OpenFileMapping・MapViewOfFile・UnmapViewOfFile・FlushViewOfFile)。
//!
//! 写像 (セクション) はページファイルかファイルを裏にする一つの実体で、見え方 (view) はその実体を利用者の範囲へ置いた
//! マッピング。名前はイベント・mutex・セマフォと同じ名前空間にあり、最後のハンドルが閉じると消える。写像そのものは見え方が残る間は生きる
//! (guest/filemap2.golden の views_only.*)。規則は全て Windows 実機で測った (guest/filemap.golden・guest/filemap2.golden・
//! guest/sharemap.golden・guest/filemapro.golden)。

pub mod calls;
pub mod create;
#[cfg(kani)]
mod proofs;
pub mod rules;
pub mod span;
pub mod table;
#[cfg(test)]
mod tests;

use crate::memory::regions::Region;
use kome::BackingId;
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use crate::cases::Kernel32Case;
use crate::memory::space::View;
use crate::sync::named::Namespace;
use crate::sync::{SectionKey, SectionProtect};

/// TRUE
const TRUE: u32 = 1;
/// FALSE
const FALSE: u32 = 0;

/// 扱わない使い方。
#[must_use]
pub fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 現在のプロセスかスレッドの疑似ハンドルは扱わない。
fn real(handle: Handle) -> Result<(), Halt> {
    if matches!(handle.0, 0xFFFF_FFFE | 0xFFFF_FFFF) { Err(refused(Kernel32Case::PseudoHandle)) } else { Ok(()) }
}

/// 表にある写像の、見え方を決める事実。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    /// 写像の権限。
    pub protect: SectionProtect,
    /// 写像の大きさ。
    pub len: u32,
    /// ファイルを裏にするか。
    pub backed: bool,
}

/// ハンドルの指すファイルの、写像を作るための事実。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileFacts {
    /// 読めるハンドルか。
    pub readable: bool,
    /// 書けるハンドルか。
    pub writable: bool,
    /// 同じハンドルの読み書きが途中か。
    pub busy: bool,
    /// ファイルの長さ。
    pub length: u64,
}

/// 表に入れる新しい写像。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct New {
    /// 中身の実体。
    pub backing: BackingId,
    /// 写像の大きさ。
    pub len: u32,
    /// 写像の権限。
    pub protect: SectionProtect,
    /// SEC_RESERVE で作ったか。
    pub reserve: bool,
}

/// 写像の関数の触る所。
pub trait Sections: Namespace {
    /// 鍵の写像の事実。
    fn facts(&self, key: SectionKey) -> Option<Facts>;

    /// ハンドルが指すファイルの事実。ファイルのハンドルでなければ `None`。
    fn file(&mut self, handle: Handle) -> Option<FileFacts>;

    /// 呼んだプロセスが持つ、`bytes` バイトの 0 で埋めた実体を作る。取れなければ `None`。
    ///
    /// # Errors
    /// kome の失敗。
    fn allot(&mut self, bytes: u32) -> Result<Option<BackingId>, Halt>;

    /// 実体の `offset` へ `bytes` を書く。書けなければ偽。
    fn fill(&mut self, backing: BackingId, offset: u64, bytes: &[u8]) -> bool;

    /// 写像を表に入れる。裏のファイルは [`Sections::settled`] が付ける。
    ///
    /// # Errors
    /// 鍵が尽きた。
    fn record(&mut self, new: New) -> Result<SectionKey, Halt>;

    /// [`create::Contents`] を読み始めてから同じファイルへ書かれた、位置と中身 (書いた順)。
    ///
    /// # Errors
    /// 呼んだスレッドが中身を読んでいない内部の障害。
    fn overwritten(&mut self) -> Result<Vec<(u64, Vec<u8>)>, Halt>;

    /// 中身を読み終えた。作った写像 `made` があれば、読んだファイルを裏にする。
    ///
    /// # Errors
    /// 写像が無いか、中身を読んでいない内部の障害。
    fn settled(&mut self, made: Option<SectionKey>) -> Result<(), Halt>;

    /// 中身を読み終えた。中身 `file` を PE の像として基底へ再配置した写像を作り、ハンドルと最後のエラー 0 を返す。PE でないファイルは
    /// 0 と ERROR_BAD_EXE_FORMAT。
    ///
    /// # Errors
    /// 測っていない像、置ける所が無い、実体を作れない、鍵かハンドルが尽きた、中身を読んでいない内部の障害。
    fn imaged(&mut self, file: &[u8]) -> Result<Answer, Halt>;

    /// 呼んだプロセスが写像の実体の参照を持つ (持っていなければ一つ得る)。
    ///
    /// # Errors
    /// 写像が無い、参照が取れない。
    fn hold(&mut self, key: SectionKey) -> Result<(), Halt>;

    /// 最後のハンドルが閉じたことを覚え、見え方も無ければ実体を放す。
    ///
    /// # Errors
    /// 写像が無い、実体を放せない。
    fn handles_closed(&mut self, key: SectionKey) -> Result<(), Halt>;

    /// 見え方を `at` に置く (始まりが 0 なら空きを探す)。
    ///
    /// # Errors
    /// 利用者の範囲の外の先頭、置き方の失敗。
    fn place(&mut self, view: View, at: Region) -> Result<Result<u32, WinError>, Halt>;

    /// `addr` を含む見え方を外す。
    ///
    /// # Errors
    /// 見え方でない確保の中のアドレス、外す途中の失敗。
    fn unmap(&mut self, addr: u32) -> Result<Result<(), WinError>, Halt>;

    /// `bytes` を見え方として書き出せるか。
    fn flushes(&mut self, bytes: Region) -> bool;
}
