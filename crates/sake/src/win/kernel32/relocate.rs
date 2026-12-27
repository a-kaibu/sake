//! ファイルを移す・写す関数 (kernel32 の `MoveFileA`・`MoveFileExA`・`CopyFileA` と W 版)。
//!
//! 名前は `CreateFileA` と同じく [`crate::win::kernel32::folders::read_path_in`] で記憶域の道筋にし、移す・写すは
//! 記憶域 ([`crate::host::Namespace::relocate`]) に任せる。開いているファイルとの共有の判定と、記憶域の失敗を
//! Windows のエラーへ写す表は関数ごとに違う。規則は全て Windows 実機で測った (guest/movecopy.golden)。W 版は
//! 名前を UTF-16 で読む他は A 版と同じ (同じ列を W 版で動かした guest/movecopyw.golden)。

use crate::svc::attributes::{Attributes, Marks};

/// 写した先の印。
///
/// 元の印 `source` (覚えていなければ作った直後の印) に ARCHIVE と在った先のファイルの印 `target` を足す
/// (attr.readonly.copy.to・target.copy_hidden_source.to・combo.copy_hidden_onto_marked.to・guest/movecopy.golden の copy.onto_temporary)。
///
/// # 契約
/// - 後: 元のファイルの印の `archived` と、在った先のファイルの印の和 @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests movecopy::the_default_host_matches_windows) @kani(copied_marks)
#[must_use]
pub const fn copied(source: Option<Marks>, target: Option<Marks>) -> Attributes {
    Marks::file_or(source, Attributes::FRESH_FILE).archived().joined(Marks::file_or(target, Attributes::FRESH_DIRECTORY))
}

