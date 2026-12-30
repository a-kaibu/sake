//! ファイルを開く (kernel32 の `CreateFileA`・`CreateFileW`・`CreateFile2`)。開いたファイルは [`crate::files::Files`] の表と
//! ハンドルに登録する。

pub mod create;
pub mod rules;
#[cfg(test)]
mod tests;

use sake_host::{FoldedPath, HostPath, OpenHow, Opened, StorageError};
use sake_kernel32_core::files::chars::Chars;
use sake_kernel32_core::pipe::naming::open::PipeOpen;
use sake_winapi::args::Handle;
use sake_winapi::step::{Answer, Halt};

use crate::files::{FileKey, Opening};
use crate::relocating::Relocating;

/// 記憶域で開いて、表に登録するファイル。
#[derive(Clone, Copy, Debug)]
pub struct Entering {
    /// 記憶域の開いたファイル。
    pub file: sake_host::FileToken,
    /// 開いた後の長さ。
    pub len: u64,
}

/// 開く関数の触る所。
pub trait Creating: Relocating {
    /// 名前がパイプを指せば開く。指さなければ `None`。
    ///
    /// # Errors
    /// パイプを開くときに拒むもの。
    fn open_pipe(&mut self, chars: Chars, asked: PipeOpen) -> Result<Option<Answer>, Halt>;

    /// 記憶域で開く。
    ///
    /// # Errors
    /// 記憶域の失敗。
    fn open_stored(&mut self, path: &HostPath, how: OpenHow) -> Result<Opened, StorageError>;

    /// 前の実行で作られたハードリンクを、表に覚える。
    fn met_link(&mut self, path: &FoldedPath, len: u64);

    /// 開いたファイルを表に登録して、指すハンドルを作る。
    ///
    /// # Errors
    /// ハンドルが尽きること。登録したファイルは閉じる。
    fn register(&mut self, entering: Entering, path: FoldedPath, opening: Opening) -> Result<(Handle, FileKey), Halt>;

    /// ディレクトリのハンドルを作る。
    ///
    /// # Errors
    /// ハンドルが尽きること。
    fn directory_handle(&mut self, path: FoldedPath, opening: Opening) -> Result<Handle, Halt>;

    /// FILE_FLAG_OVERLAPPED で開いたファイルにする。
    ///
    /// # Errors
    /// 合図を作れないこと。
    fn made_overlapped(&mut self, key: FileKey) -> Result<(), Halt>;

    /// ハンドルに継承の印を付ける。
    fn inherit(&mut self, handle: Handle, inherit: bool);
}
