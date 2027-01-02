//! shell32 の処理の関数が触る所と、関数の間で分け合う覚え。

use sake_host::{Change, HostPath, StorageError};
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::memory::heaps::global::Contents;
use sake_pe::Resources;
use sake_save::Save;
use sake_text::Wtf8;
use sake_winapi::alloc::Blocks;
use sake_winapi::args::{Handle, Hwnd};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Halt, refuse_fault};
use sake_winapi::word::Word;
use sake_winfiles::arranging::Arranging;

use crate::notify::Icons;
use crate::cases::Shell32Case;
use crate::change::Namespace;
use crate::com::Interface;
use crate::extract::calls::Extracted;
use crate::folders::Lookups;
use crate::item::Item;
use crate::objects::Objects;
use crate::store::Stores;

#[cfg(test)]
pub(crate) mod testing;
#[cfg(test)]
mod tests;

/// プロセスの shell32 の覚え: 前の呼び出しで見たもの (後の呼び出しの最後のエラーを変える) と、作ったオブジェクト。
#[derive(Debug, Default, Save)]
pub struct Known {
    /// SHPathPrepareForWriteA が無い道筋で失敗したか (プロセスで最初のその呼び出しだけ、最後のエラーが違う)。
    pub missing_prepared: bool,
    /// 無いドライブの名前を ITEMIDLIST の呼び出しが読んだか (プロセスで最初の呼び出しだけ、最後のエラーが違う)。
    pub drive_missed: bool,
    /// 尋ねた利用者のフォルダー。
    pub lookups: Lookups,
    /// ITEMIDLIST を求めた CSIDL の番号の集合。
    pub located: u64,
    /// 文書のフォルダーの番号を SHGetFileInfoW で問うたことがあるか。
    pub documents_listed: bool,
    /// シェルが名前を扱ったか (SHChangeNotify の最後のエラーが変わる)。
    pub namespace: Namespace,
    /// 道筋から作った項目。
    pub items: Objects<Item>,
    /// ウィンドウのプロパティの保管所。
    pub stores: Stores,
    /// 通知領域に登録したアイコン。
    pub icons: Icons,
    /// プロセスが自分で決めた AppUserModelID。
    pub app_id: Option<Vec<u16>>,
}

/// ウィンドウのハンドルの指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    /// 在るウィンドウ。
    Alive,
    /// デスクトップのウィンドウ。
    Desktop,
    /// ウィンドウでない。
    Absent,
}

/// 処理の関数の触る所。
pub trait Shell {
    /// 呼んだプロセスのファイル。
    fn files(&mut self) -> &mut dyn Arranging;
    /// 呼んだプロセスのメモリとヒープ。
    fn heap(&mut self) -> &mut dyn Blocks;
    /// プロセスの shell32 の覚え。
    fn known(&mut self) -> &mut Known;
    /// 動いているプログラムの番地の幅。
    fn word(&self) -> Word;
    /// 実行ファイルの完全なパス (UTF-16、終わりの 0 を含めない)。
    fn exe_path(&self) -> Vec<u16>;
    /// 呼んだスレッドが COM を初期化しているか。
    fn com_ready(&mut self) -> bool;

    /// ハンドル `hwnd` の指すもの。
    fn window(&mut self, hwnd: Hwnd) -> Window;
    /// システムの ANSI のコードページ。
    fn code_page(&self) -> CodePage;

    /// `GlobalAlloc` のブロック `handle` の今の中身。
    ///
    /// # Errors
    /// ブロックでないハンドル。
    fn block(&mut self, handle: Handle) -> Result<Contents, Halt>;

    /// `GlobalAlloc` のブロック `handle` を返す。
    ///
    /// # Errors
    /// ブロックでないハンドル。
    fn free_block(&mut self, handle: Handle) -> Result<(), Halt>;

    /// 関数の表 `interface` を指す、新しい COM の区画。
    ///
    /// # Errors
    /// 作れない区画。
    fn create(&mut self, interface: Interface) -> Result<u32, Halt>;

    /// [`Shell::create`] の区画を空ける。
    ///
    /// # Errors
    /// 空けられない区画。
    fn discard(&mut self, pointer: u32) -> Result<(), Halt>;

    /// 動いている実行ファイル自身の、読み込んだ番地と資源の表。資源のディレクトリが無ければ `None`。
    fn own_resources(&self) -> Option<(u32, Resources)>;

    /// 共有でない新しいアイコンのハンドル。ハンドルが尽きれば `None`。
    fn extracted(&mut self, icon: Extracted) -> Option<u32>;
}

/// 呼んだプロセスのメモリ。
pub(crate) fn guest(state: &mut dyn Shell) -> Guest<'_> {
    state.files().guest()
}

/// 扱わない使い方。
pub(crate) fn refused(case: Shell32Case) -> Halt {
    Halt::Refused(case.into())
}

/// C: の `parts` のフォルダーを、上のフォルダーも一緒に、無ければ作る (道筋を答えたフォルダーは Windows では必ずある)。
///
/// # 契約
/// - 後: 記憶域にその名前のものがある (同じ名前のファイルがあればそのまま) @test(sake::guests folderw::the_default_host_matches_windows)
pub(crate) fn ensure(state: &mut dyn Shell, parts: &[&str]) -> Result<(), Halt> {
    let path = HostPath::new(parts.iter().map(|part| Wtf8::from(*part)).collect());
    match state.files().apply(&path, Change::CreateTree) {
        Ok(()) | Err(StorageError::AlreadyExists) => Ok(()),
        Err(error) => Err(Halt::Storage(error)),
    }
}

/// `bytes` を CoTaskMemFree で返せるブロックに置き、その番地を返す。
///
/// # 契約
/// - 拒む: 取れないヒープ
/// - 後: `bytes` を写したブロックの番地 @test(a_copy_stands_in_its_own_block) @test(sake::guests parsename::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn heap_copy(state: &mut dyn Shell, bytes: &[u8]) -> Result<u32, Halt> {
    let exhausted = || refused(Shell32Case::HeapExhausted);
    let len = u32::try_from(bytes.len()).map_err(|_| exhausted())?;
    let block = state.heap().take(len, false)?.ok_or_else(exhausted)?;
    refuse_fault(guest(state).write(Va::new(block), bytes), Shell32Case::UnwritableBuffer)?;
    Ok(block)
}

/// `bytes` をブロックに置き、その番地を `out` に書く。
///
/// # 契約
/// - 拒む: [`heap_copy`] の拒むものと書けない出力先
/// - 後: `out` にブロックの番地 @test(sake::guests shfolder::the_default_host_matches_windows)
pub(crate) fn give(state: &mut dyn Shell, bytes: &[u8], out: WordOut) -> Result<(), Halt> {
    let block = heap_copy(state, bytes)?;
    refuse_fault(guest(state).write(out.at(), &out.encoded(block)), Shell32Case::UnwritableOut)
}
