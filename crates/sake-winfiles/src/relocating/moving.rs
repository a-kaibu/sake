//! 移す関数 (`MoveFileA`・`MoveFileExA`・`MoveFileWithProgressA` と W 版)。

use crate::relocating::Move;
use sake_advapi32_core::inherit::Node;
use sake_host::{Relocate, Relocation, StorageError};
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::files::attributes::{self, Marks};
use sake_winapi::encoding::Encoding;
use sake_winapi::args::Flags;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::CodeAt;
use sake_winapi::step::{Answer, Halt};

use super::rules::{guarded, into_itself, move_error, move_flags};
use super::{Pair, Relocating, TRUE, answer, length_of, read_pair, refused};
use crate::changing::rules::{Doing, NAME_ONLY, permits};
use crate::files::obstacle_error;
use crate::path::Ending;
use crate::volume::Kind;

/// 開いているファイルと写像と印が移すのを拒むなら、そのエラー。
fn refusal(state: &mut dyn Relocating, pair: &Pair, replace: bool) -> Result<Option<WinError>, Halt> {
    let (from, to) = (pair.from.folded(), pair.to.folded());
    if let Some(obstacle) = state.table().name_obstacle(&from, NAME_ONLY) {
        return Ok(Some(obstacle_error(obstacle)));
    }
    // 中のファイルを開いていれば、FILE_SHARE_DELETE でも移さない (move.dir_open_inside・move.dir_open_inside_shared_delete)。
    if state.table().held_below(&from) {
        return Ok(Some(WinError::ACCESS_DENIED));
    }
    if state.mapped_below(&from) {
        return Err(refused(Kernel32Case::MoveAroundMapping));
    }
    if into_itself(&from, &to) {
        return Ok(Some(WinError::INVALID_PARAMETER));
    }
    if replace && from != to {
        // FILE_SHARE_DELETE で開いていても置き換えない (guest/movecopy.golden の ex.replace_open_target_shared_delete)。
        if state.table().held_at(&to) {
            return Ok(Some(WinError::ACCESS_DENIED));
        }
        if state.table().in_table(&to) {
            return Err(refused(Kernel32Case::ReplaceClosedAwaitingRequests));
        }
        // 読み取り専用のファイルは置き換えない (guest/fileattr.golden の target.replace_readonly)。
        if guarded(state.remembered(&to), attributes::READONLY) {
            return Ok(Some(WinError::ACCESS_DENIED));
        }
    }
    Ok(None)
}

/// DACL が移すのを許すことを確かめ、移すものの記述子を固定する (移したものは前の記述子を持ったままになる、
/// guest/namedsec.golden の moved)。
fn secured(state: &mut dyn Relocating, pair: &Pair) -> Result<(), Halt> {
    let (from, to) = (pair.from.folded(), pair.to.folded());
    if !state.table().secured() || from == to {
        return Ok(());
    }
    let node = if length_of(state, &pair.from) == Err(StorageError::IsDirectory) { Node::Folder } else { Node::File };
    let placed = match node {
        Node::File => Doing::PutFile,
        Node::Folder => Doing::MakeFolder,
    };
    let elevated = state.elevated();
    if !permits(state.table(), elevated, &from, Doing::Remove(node)) || !permits(state.table(), elevated, &to, placed) {
        return Err(refused(Kernel32Case::UnmeasuredSecurity));
    }
    state.table().pin_security(&from, node);
    Ok(())
}

/// 道筋 `pair.from` のファイルかディレクトリを `pair.to` へ移す (`replace` なら先に在るファイルを置き換える)。
///
/// FILE_SHARE_DELETE の無いハンドルで元を開いていれば ERROR_SHARING_VIOLATION、ディレクトリの中のファイルか置き換える
/// 先を開いていれば ERROR_ACCESS_DENIED、ディレクトリを自分の下へ移すなら ERROR_INVALID_PARAMETER、読み取り専用の
/// ファイルを置き換えるなら ERROR_ACCESS_DENIED で FALSE。他は移して、開いているファイルの道筋と属性を付け替え、移した
/// ファイルに ARCHIVE を足して TRUE (最後のエラーは変えない)。
///
/// # Errors
/// 中のファイルの写像が残るディレクトリを移すこと、置き換える先をゲストが閉じて要求の終端を待つこと、DACL が許さない
/// こと、Windows のエラーに写さない記憶域の失敗。
pub fn move_pair(state: &mut dyn Relocating, pair: &Pair, replace: bool) -> Result<Answer, Halt> {
    if let Some(error) = refusal(state, pair, replace)? {
        return Ok(answer(error));
    }
    let (from, to) = (pair.from.folded(), pair.to.folded());
    let over = replace && from != to && length_of(state, &pair.to).is_ok();
    let kind = if state.watching() {
        match state.kind_of(&pair.from, Ending::Name)? {
            Ok(kind) => kind,
            // 開けない名前は、続く移動がその失敗で終わるので、種類は使われない。
            Err(WinError { .. }) => Kind::File,
        }
    } else {
        Kind::File
    };
    secured(state, pair)?;
    if let Err(error) = state.shift(&pair.from, &pair.to, Relocation { how: Relocate::Move, replace }) {
        return match move_error(error) {
            Some(guest) => Ok(answer(guest)),
            None => Err(Halt::Storage(error)),
        };
    }
    let now = state.clock();
    if from != to {
        state.table().renamed(&from, &to, over, now);
        state.moved_mapping(&from, &to);
    }
    // 移したファイルは ARCHIVE を持つ (attr.readonly.move.to)。ディレクトリの印は変えない (rodir.rename.to)。
    let mut archived = false;
    if let Some(Marks::File(marks)) = state.remembered(&to) {
        archived = marks != marks.archived();
        state.keep(to.clone(), Marks::File(marks.archived()));
    }
    state.told_move((&from, &to), kind, Move { replaced: over, archived })?;
    Ok(Answer::new(TRUE))
}

/// 二つの名前を読んで移す。
fn move_names(state: &mut dyn Relocating, chars: Encoding, (from, to): (Va, Va), replace: bool) -> Result<Answer, Halt> {
    match read_pair(state, chars, from, to)? {
        Ok(pair) => move_pair(state, &pair, replace),
        Err(error) => Ok(answer(error)),
    }
}

/// A 版か W 版の MoveFileEx。REPLACE_EXISTING なら先に在るファイルを置き換える。COPY_ALLOWED・WRITE_THROUGH・0x100 は
/// 答えを変えない。
///
/// # Errors
/// 測っていない旗と、[`move_pair`] の拒むもの。
pub fn move_file_ex(state: &mut dyn Relocating, chars: Encoding, (from, to, flags): (Va, Va, Flags)) -> Result<Answer, Halt> {
    let replace = move_flags(flags.0).ok_or_else(|| refused(Kernel32Case::MoveFlagsUnmeasured))?;
    move_names(state, chars, (from, to), replace)
}

/// `MoveFileA`: 旗 0 の MoveFileExA と同じ。
///
/// # Errors
/// [`move_pair`] の拒むもの。
pub fn move_file_a(state: &mut dyn Relocating, names: (Va, Va)) -> Result<Answer, Halt> {
    move_names(state, Encoding::Ansi, names, false)
}

/// `MoveFileW`。
///
/// # Errors
/// [`move_pair`] の拒むもの。
pub fn move_file_w(state: &mut dyn Relocating, names: (Va, Va)) -> Result<Answer, Halt> {
    move_names(state, Encoding::Wide, names, false)
}

/// `MoveFileWithProgressA(元, 先, 進み具合の関数, 渡す値, 旗)`。進み具合の関数は、ボリュームをまたいで写すときだけ呼ぶ。
/// sake の移し元と先は同じボリュームの中なので呼ばない。
///
/// # Errors
/// [`move_file_ex`] の拒むもの。
pub fn move_file_with_progress_a(state: &mut dyn Relocating, (from, to, _progress, _data, flags): (Va, Va, CodeAt, Va, Flags)) -> Result<Answer, Halt> {
    move_file_ex(state, Encoding::Ansi, (from, to, flags))
}

/// `MoveFileWithProgressW`。
///
/// # Errors
/// [`move_file_ex`] の拒むもの。
pub fn move_file_with_progress_w(state: &mut dyn Relocating, (from, to, _progress, _data, flags): (Va, Va, CodeAt, Va, Flags)) -> Result<Answer, Halt> {
    move_file_ex(state, Encoding::Wide, (from, to, flags))
}
