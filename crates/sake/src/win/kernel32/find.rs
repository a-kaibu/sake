//! ファイルの検索 (kernel32 の `FindFirstFileA`・`FindFirstFileW`・`FindFirstFileExA`・`FindFirstFileExW`・`FindNextFileA`・`FindNextFileW`・`FindClose`)。
//!
//! 全て Windows 実機 (guest/findfile.golden) で測った規則:
//! - 名前の最後の部分は型紙 (`*`・`?` を NT の型紙にした DOS の決まり。[`crate::win::kernel32::path::matches`])。根でない
//!   ディレクトリは `.`・`..` が先、その後は NTFS の名前の順 (大文字にして比べる)。名前は置かれた綴りのまま。
//! - 見つかれば WIN32_FIND_DATAA を書いて検索のハンドルを返し、最後のエラーは変えない。属性はファイルが
//!   FILE_ATTRIBUTE_ARCHIVE (FILE_ATTRIBUTE_TEMPORARY で作ったものはそれも)、ディレクトリ (`.`・`..` も) が FILE_ATTRIBUTE_DIRECTORY (sake の記憶域は属性を持たない。
//!   GetFileAttributesA と同じ)。8.3 の別名は空 (CI の実機は 8.3 の名前を作らない)。dwReserved0 は実機が決まった値を
//!   書かないので 0。三つの時刻は [`crate::svc::stamps`] が
//!   実行の間だけ覚えるもの (実機で作ったばかりのファイルの時刻は今から 1 分の内で、作った時刻が書いた時刻と触った時刻より後でない)。
//! - 失敗は INVALID_HANDLE_VALUE で何も書かない: 無いファイル・合うものが無い型紙は ERROR_FILE_NOT_FOUND、無い
//!   ディレクトリは ERROR_PATH_NOT_FOUND、空の名前は ERROR_PATH_NOT_FOUND、区切りで終わる名前は ERROR_INVALID_PARAMETER。
//! - FindNextFileA は次を書いて TRUE (最後のエラーは変えない)、終わりは何も書かずに FALSE と ERROR_NO_MORE_FILES (何度でも)。
//! - FindClose は TRUE (最後のエラーは変えない)、閉じたハンドルをもう一度閉じると FALSE と ERROR_NOACCESS。
//!
//! W 版 (guest/findfilew.golden) は名前が UTF-16 の他は同じで、ANSI のコードページに無い文字の名前もそのまま返す。検索の
//! ハンドルは A 版と W 版で同じもので、名前は返すときに頼まれた形にする。W 版は予約の二つの欄に触れない。
//!
//! 名前と別名は 0 までを書き、その後ろのバイトには触れない (guest/findex.golden の touched)。
//!
//! 測っていない使い方 (ファイルの中を探す道筋、閉じたハンドルの
//! FindNextFileA、検索のハンドルでない値) は `Unsupported`。


#[cfg(kani)]
mod proofs;
use sake_save::Save;
use sake_ordered::BTreeMap;
use std::collections::VecDeque;

use crate::text::Wtf8;
use crate::svc::stamps::Stamp;

/// 検索のハンドルの最初の値と間隔 (カーネルのハンドルと GDI のハンドルの範囲の外)。
const FIRST_HANDLE: u32 = 0x00F0_0000;
/// 続けて出す検索のハンドルの間隔。
pub const HANDLE_STEP: u32 = 8;

/// 見つけた一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Found {
    /// 記憶域の名前 (置かれた綴り)。
    #[save(1)]
    pub name: Wtf8,
    /// 属性。
    #[save(2)]
    pub attributes: u32,
    /// 長さ。
    #[save(3)]
    pub len: u64,
    /// 時刻。
    #[save(4)]
    pub stamp: Stamp,
}

/// 検索のハンドルの表。
#[derive(Debug, Save)]
pub struct Finds {
    /// 開いている検索の、まだ返していないもの。
    #[save(1)]
    pub open: BTreeMap<u32, VecDeque<Found>>,
    /// 次に渡すハンドル。
    #[save(2)]
    pub next: u32,
}

impl Default for Finds {
    fn default() -> Finds {
        Finds { open: BTreeMap::new(), next: FIRST_HANDLE }
    }
}

impl Finds {
    /// `handle` が前に渡して閉じたハンドルか。
    ///
    /// # 契約
    /// - 後: 渡したハンドルの範囲と間隔にあり、開いていなければ真 @test(sake::guests findfile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 手はどの値でも (表を引くだけ)
    #[must_use]
    pub fn closed(&self, handle: u32) -> bool {
        given(handle, self.next) && !self.open.contains_key(&handle)
    }
}

/// `handle` が、次に渡す番号が `next` の表の、前に渡した検索のハンドルか。
///
/// # 契約
/// - 後: 最初の番号から `next` の前までの、間隔に合う番号だけ真。INVALID_HANDLE_VALUE は渡さないので偽 @kani(find_handles_given) @test(sake::guests findfile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
const fn given(handle: u32, next: u32) -> bool {
    FIRST_HANDLE <= handle && handle < next && handle.wrapping_sub(FIRST_HANDLE).is_multiple_of(HANDLE_STEP)
}

