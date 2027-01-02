//! 写す関数 (`CopyFileA`・`CopyFileW`)。

use sake_host::{Change, Relocate, Relocation};
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::files::attributes::{self, Marks};
use sake_winapi::encoding::Encoding;
use sake_winapi::args::Bool32;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::rules::{SOURCE, TARGET, USER_MAPPED_FILE, copied, copy_error, guarded, only_target_blocked};
use super::{Pair, Relocating, TRUE, answer, length_before, length_of, read_pair, refused, same_file};
use crate::changing::rules::{Doing, permits};
use crate::files::{Span, Usage, obstacle_error};
use crate::stamps::Entry;

/// 写し先を開いているファイルと印と写像が写すのを拒むなら、そのエラー。
fn refusal(state: &mut dyn Relocating, pair: &Pair, fail: bool) -> Result<Option<WinError>, Halt> {
    let (from, to) = (pair.from.folded(), pair.to.folded());
    if same_file(state, &pair.from, &pair.to)? {
        return Ok(Some(if fail { WinError::FILE_EXISTS } else { WinError::SHARING_VIOLATION }));
    }
    if let Some(obstacle) = state.obstacle(&from, SOURCE).or_else(|| state.obstacle(&to, TARGET)) {
        return Ok(Some(obstacle_error(obstacle)));
    }
    // 読み取り専用・隠し・システムのファイルへは写さない (attr.readonly.copy_onto・target.copy_onto_hidden・target.copy_onto_system)。
    if !fail && guarded(state.remembered(&to), attributes::READONLY | attributes::HIDDEN | attributes::SYSTEM) {
        return Ok(Some(WinError::ACCESS_DENIED));
    }
    // 写像の残るファイルへは写さない (guest/filemapro.golden の copy_over)。
    if !fail && state.mapped(&to).is_some() {
        return Ok(Some(USER_MAPPED_FILE));
    }
    Ok(None)
}

/// 写しが開いたハンドルと衝突するのは、元でなく先か (SHFileOperation は、先の衝突を別の番号にする。guest/shlocked.golden の copy.*)。
///
/// # 契約
/// - 後: 元は衝突せず先が衝突すれば真 @test(sake::guests shlocked::the_default_host_matches_windows)
pub fn target_held(state: &mut dyn Relocating, pair: &Pair) -> bool {
    let (from, to) = (pair.from.folded(), pair.to.folded());
    let source = state.obstacle(&from, SOURCE);
    let target = state.obstacle(&to, TARGET);
    only_target_blocked(source, target)
}

/// 道筋 `pair.from` のディレクトリの中のファイルを開いているか (MoveFile は ERROR_ACCESS_DENIED、SHFileOperation は 0x20。
/// guest/shlocked.golden の move directory with held)。
///
/// # 契約
/// - 後: 中のファイルを開いていれば真 @test(sake::guests shlocked::the_default_host_matches_windows)
pub fn source_held_below(state: &mut dyn Relocating, pair: &Pair) -> bool {
    let from = pair.from.folded();
    state.table().held_below(&from)
}

/// 道筋 `pair.from` のファイルの中身を `pair.to` へ写す (`fail` なら先が在れば写さない)。
///
/// 同じファイル (ハードリンクの二つの名前も) へは、`fail` なら ERROR_FILE_EXISTS、でなければ ERROR_SHARING_VIOLATION。
/// 開いたハンドルの共有と衝突すれば ERROR_SHARING_VIOLATION、`fail` でなく先が読み取り専用・隠し・システムなら
/// ERROR_ACCESS_DENIED、写像の残るファイルなら ERROR_USER_MAPPED_FILE で FALSE。写した範囲に元か先の錠があれば
/// [`copy_locked`]。他は写して、先の長さと印と書いた時刻を直し、最後のエラーを 0 にして TRUE。
///
/// # Errors
/// DACL が許さないことと、Windows のエラーに写さない記憶域の失敗。
pub fn copy_pair(state: &mut dyn Relocating, pair: &Pair, fail: bool) -> Result<Answer, Halt> {
    if let Some(error) = refusal(state, pair, fail)? {
        return Ok(answer(error));
    }
    let (from, to) = (pair.from.folded(), pair.to.folded());
    let (source, target) = (state.remembered(&from), state.remembered(&to));
    let over = !fail && length_of(state, &pair.to).is_ok();
    let before = length_before(state, &pair.to)?;
    let elevated = state.elevated();
    if !permits(state.table(), elevated, &from, Doing::Read) || !permits(state.table(), elevated, &to, Doing::PutFile) {
        return Err(refused(Kernel32Case::UnmeasuredSecurity));
    }
    let len = match state.shift(&pair.from, &pair.to, Relocation { how: Relocate::Copy, replace: !fail }) {
        Ok(len) => len,
        Err(error) => {
            return match copy_error(error) {
                Some(guest) => Ok(answer(guest)),
                None => Err(Halt::Storage(error)),
            };
        }
    };
    let whole = Span::within(sake_geom::Span { start: 0, len });
    if state.table().locked(&from, whole, Usage::Read) || state.table().locked(&to, whole, Usage::Write) {
        return copy_locked(state, pair, over);
    }
    let now = state.clock();
    state.table().replaced(&to, len);
    state.table().wrote_copy(&from, &to, over, now);
    state.keep(to.clone(), Marks::File(copied(source, target)));
    state.told_copy(&to, before, len)?;
    Ok(Answer { error: Some(WinError::SUCCESS), ..Answer::new(TRUE) })
}

/// 写す範囲に錠があった CopyFileA の終わり: 途中まで作った (`over` なら在ったものに書いた) 写し先を消して
/// ERROR_LOCK_VIOLATION (在った写し先も残らない、guest/filelock.golden の copy.first・copy.over)。
///
/// # Errors
/// 写し先を開いたままか、変化の通知があること、写し先を消せないこと。
fn copy_locked(state: &mut dyn Relocating, pair: &Pair, over: bool) -> Result<Answer, Halt> {
    let (from, to) = (pair.from.folded(), pair.to.folded());
    if state.table().in_table(&to) {
        return Err(refused(Kernel32Case::CopyLockedOntoOpen));
    }
    if state.watching() {
        return Err(refused(Kernel32Case::CopyLockedWatched));
    }
    state.apply(&pair.to, Change::RemoveFile).map_err(Halt::Storage)?;
    let now = state.clock();
    state.table().wrote_copy(&from, &to, over, now);
    state.table().removed(&to, Entry::File, now);
    Ok(answer(WinError::LOCK_VIOLATION))
}

/// 二つの名前を読んで写す。
fn copy_names(state: &mut dyn Relocating, chars: Encoding, (from, to, fail): (Va, Va, Bool32)) -> Result<Answer, Halt> {
    match read_pair(state, chars, from, to)? {
        Ok(pair) => copy_pair(state, &pair, fail.0 != 0),
        Err(error) => Ok(answer(error)),
    }
}

/// `CopyFileA`。`bFailIfExists` が 0 でなければ先が在るとき写さない。
///
/// # Errors
/// [`copy_pair`] の拒むもの。
pub fn copy_file_a(state: &mut dyn Relocating, args: (Va, Va, Bool32)) -> Result<Answer, Halt> {
    copy_names(state, Encoding::Ansi, args)
}

/// `CopyFileW`。
///
/// # Errors
/// [`copy_pair`] の拒むもの。
pub fn copy_file_w(state: &mut dyn Relocating, args: (Va, Va, Bool32)) -> Result<Answer, Halt> {
    copy_names(state, Encoding::Wide, args)
}
