//! 名前の属性を変える (kernel32 の `SetFileAttributesA`・`SetFileAttributesW`)。
//!
//! sake の記憶域は属性を持たないので、変えた属性は実行の間だけ道筋ごとに覚え ([`crate::files::Files::mark`])、
//! GetFileAttributesA・FindFirstFileA が答え、CreateFileA・DeleteFileA・RemoveDirectoryA・CopyFileA・MoveFileExA が
//! 読み取り専用・隠し・システムの印で拒む。どの立つ所が残るかは CI の Windows で測った (guest/fileattr.golden の attr.*・bit.*)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_host::{FoldedPath, HostPath};
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::files::attributes::{Attributes, Marks, TEMPORARY};
use sake_winapi::encoding::Encoding;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::Flags;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::path::reading::read_path;
use crate::volume::{Kind, Volumes};
use crate::watches::Kinds;

const TRUE: u32 = 1;
const FALSE: u32 = 0;

/// 属性を変える関数の触る所。
pub trait Marking: Volumes {
    /// 名前の覚えている属性。
    fn remembered(&mut self, path: &FoldedPath) -> Option<Marks>;

    /// 名前の属性を覚える。
    fn keep(&mut self, path: FoldedPath, marks: Marks);

    /// 名前 `path` が、前の実行で作られたリンクのある (まだ知らない) ファイルの名前なら、組に入れる。
    fn adopt(&mut self, path: &HostPath);

    /// 名前の変化を見張りに知らせる。
    ///
    /// # Errors
    /// 合図を送れない。
    fn changed(&mut self, path: &FoldedPath, kinds: Kinds) -> Result<(), Halt>;
}

/// 種類 `kind` の、覚えていない名前の印 (作った直後の印)。
///
/// # 契約
/// - 後: ファイルなら `FRESH_FILE`、ディレクトリなら `FRESH_DIRECTORY` の印 @kani(set_attributes_by_kind)
const fn fresh(kind: Kind) -> Marks {
    match kind {
        Kind::File => Marks::File(Attributes::FRESH_FILE),
        Kind::Directory => Marks::Directory(Attributes::FRESH_DIRECTORY),
    }
}

/// 種類 `kind` の名前へ SetFileAttributesA で `bits` を渡したときに覚える印。
///
/// # 契約
/// - 拒む: ディレクトリへ TEMPORARY を渡せば `None` (bit.b08 の dir)
/// - 後: 種類の印の [`Attributes::set`] @test(sake::guests fileattr::the_default_host_matches_windows) @kani(set_attributes_by_kind)
#[must_use]
pub const fn marks_of(kind: Kind, bits: u32) -> Option<Marks> {
    match kind {
        Kind::File => Some(Marks::File(Attributes::set(bits))),
        Kind::Directory if bits & TEMPORARY != 0 => None,
        Kind::Directory => Some(Marks::Directory(Attributes::set(bits))),
    }
}

/// 種類 `kind` の名前 `path` の印を `marks` にし、変われば属性の変化を知らせる。
///
/// # 契約
/// - 後: 印を覚え、前と違えば見張りに属性の変化を知らせる @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests ntbasic::the_default_host_matches_windows)
///
/// # Errors
/// 合図を送れない。
pub fn remember(state: &mut dyn Marking, path: &FoldedPath, kind: Kind, marks: Marks) -> Result<(), Halt> {
    let before = state.remembered(path).absent(Absent::Unset, fresh(kind));
    state.keep(path.clone(), marks);
    state.changed(path, Kinds::ATTRIBUTES.when(before != marks))
}

/// 名前 `name` の属性を `bits` にする。
fn set(state: &mut dyn Marking, chars: Encoding, (name, bits): (Va, Flags)) -> Result<Answer, Halt> {
    let (path, ending) = match read_path(state, name, chars)? {
        Ok(read) => read,
        Err(error) => return Ok(Answer::fail(error, FALSE)),
    };
    if path.parts().is_empty() {
        return Err(Halt::Refused(Kernel32Case::PathWithoutName.into()));
    }
    let kind = match state.kind_of(&path, ending)? {
        Ok(kind) => kind,
        Err(error) => return Ok(Answer::fail(error, FALSE)),
    };
    let Some(marks) = marks_of(kind, bits.0) else { return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)) };
    // 開かずに変えた属性も、リンクの他の名前で見えるようにする。
    state.adopt(&path);
    remember(state, &path.folded(), kind, marks)?;
    Ok(Answer::new(TRUE))
}

/// `SetFileAttributesA`。
///
/// ファイルは `bits` の残る立つ所 ([`Attributes::set`]) を、ディレクトリはそれを覚えて TRUE (最後の
/// エラーは変えない)。ディレクトリへ TEMPORARY を渡せば ERROR_INVALID_PARAMETER、ファイルの名前が区切りで終われば
/// ERROR_DIRECTORY、無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND、名前の誤りはそのエラーで FALSE。
/// 開いているファイルにも変える (attr.*・bit.*・open.exclusive.readonly)。
///
/// # Errors
/// [`read_path`] の拒む名前、根 (属性を変えるのは測っていない)、記憶域の失敗。
pub fn set_file_attributes_a(state: &mut dyn Marking, args: (Va, Flags)) -> Result<Answer, Halt> {
    set(state, Encoding::Ansi, args)
}

/// `SetFileAttributesW`: UTF-16 の名前の [`set_file_attributes_a`]。
///
/// # Errors
/// [`set_file_attributes_a`] と同じ。
pub fn set_file_attributes_w(state: &mut dyn Marking, args: (Va, Flags)) -> Result<Answer, Halt> {
    set(state, Encoding::Wide, args)
}
