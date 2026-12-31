//! ハードリンクとシンボリックリンク (`CreateHardLinkA`・`CreateSymbolicLinkA` と W 版)。
//!
//! 中身を指す名前を足すのは記憶域 ([`sake_host::Namespace::link`])。規則は Windows 実機で測った (guest/hardlink.golden):
//! 足す名前は区切りで終わってもよく、元のファイルの名前が区切りで終われば ERROR_DIRECTORY。安全性の記述子は使わない。
//! 成功は最後のエラーを変えない。
//!
//! シンボリックリンクは SeCreateSymbolicLinkPrivilege が要る。sake の普段のトークンは持たないので、NULL でない引数 (ANSI 版は
//! 読める引数) は道筋や旗の中身によらず ERROR_PRIVILEGE_NOT_HELD (guest/symlink.golden)。特権を持つ管理者に上げたプロセスは
//! 止まる。

use sake_kernel32_core::cases::Kernel32Case;
use sake_winapi::encoding::Encoding;
use sake_winapi::args::Flags;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::rules::move_error;
use super::{Relocating, TRUE, answer, length_of, refused};
use crate::files::Length;
use crate::path::Ending;
use crate::path::reading::read_path;

/// `UNICODE_STRING` に入る単位の上限。
const MAX_UNICODE_UNITS: usize = 32_767;

/// 文字の形 `chars` の名前 `existing` のファイルに、名前 `name` を足す。元の名前が区切りで終わるファイルは
/// ERROR_DIRECTORY、消えるのを待つファイルは ERROR_ACCESS_DENIED、記憶域の失敗は [`move_error`] のエラー (名前を移す
/// 失敗と同じ) で FALSE。他は名前を足して TRUE。
///
/// # Errors
/// [`read_path`] の拒むもの、名前の無い道筋 (根)、ディレクトリの変化の通知があること、[`move_error`] の写さない記憶域の失敗。
fn hard_link(state: &mut dyn Relocating, chars: Encoding, (name, existing): (Va, Va)) -> Result<Answer, Halt> {
    let (existing, ending) = match read_path(state, existing, chars)? {
        Ok(read) => read,
        Err(error) => return Ok(answer(error)),
    };
    let name = match read_path(state, name, chars)? {
        Ok((path, _)) => path,
        Err(error) => return Ok(answer(error)),
    };
    if existing.parts().is_empty() || name.parts().is_empty() {
        return Err(refused(Kernel32Case::PathWithoutName));
    }
    if ending == Ending::Separator
        && let Err(error) = state.kind_of(&existing, ending)?
    {
        return Ok(answer(error));
    }
    if state.table().vanishing(&existing) {
        return Ok(answer(WinError::ACCESS_DENIED));
    }
    if state.watching() {
        return Err(refused(Kernel32Case::LinkWatched));
    }
    if let Err(error) = state.link(&existing, &name) {
        return match move_error(error) {
            Some(guest) => Ok(answer(guest)),
            None => Err(Halt::Storage(error)),
        };
    }
    let len = length_of(state, &existing).map_err(Halt::Storage)?;
    let now = state.clock();
    state.table().link(&existing.folded(), name.folded(), Length { len, now });
    Ok(Answer::new(TRUE))
}

/// `CreateHardLinkA(名前, 元の名前, 安全性)`。
///
/// # Errors
/// [`read_path`] の拒むものと、根・変化の通知・写さない記憶域の失敗。
pub fn create_hard_link_a(state: &mut dyn Relocating, (name, existing, _security): (Va, Va, Va)) -> Result<Answer, Halt> {
    hard_link(state, Encoding::Ansi, (name, existing))
}

/// `CreateHardLinkW`。
///
/// # Errors
/// [`create_hard_link_a`] と同じ。
pub fn create_hard_link_w(state: &mut dyn Relocating, (name, existing, _security): (Va, Va, Va)) -> Result<Answer, Halt> {
    hard_link(state, Encoding::Wide, (name, existing))
}

/// リンクの名前 `name` と指す先 `target` のシンボリックリンクを作る答え。どちらかが NULL なら
/// ERROR_INVALID_PARAMETER (他方は読まない)。ANSI で読めなければ access violation。他は道筋と旗によらず
/// ERROR_PRIVILEGE_NOT_HELD。
fn symbolic_link(state: &mut dyn Relocating, chars: Encoding, (name, target): (Va, Va)) -> Result<Answer, Halt> {
    if name.get() == 0 || target.get() == 0 {
        return Ok(answer(WinError::INVALID_PARAMETER));
    }
    // ANSI 版は特権を調べる前に二つの名前を変換するので、読めなければ例外になる。W 版は名前を読まずに特権を調べる。
    if chars == Encoding::Ansi {
        for text in [name, target] {
            state.guest().c_string(text, MAX_UNICODE_UNITS)?.ok_or_else(|| refused(Kernel32Case::NameOverMaxPath))?;
        }
    }
    if state.elevated() {
        return Err(refused(Kernel32Case::ElevatedSymbolicLink));
    }
    Ok(answer(WinError::PRIVILEGE_NOT_HELD))
}

/// `CreateSymbolicLinkA(リンクの名前, 指す先, 旗)`。
///
/// # Errors
/// 長すぎる名前と、特権を持つ (管理者に上げた) プロセス。
pub fn create_symbolic_link_a(state: &mut dyn Relocating, (name, target, _flags): (Va, Va, Flags)) -> Result<Answer, Halt> {
    symbolic_link(state, Encoding::Ansi, (name, target))
}

/// `CreateSymbolicLinkW`。
///
/// # Errors
/// 特権を持つ (管理者に上げた) プロセス。
pub fn create_symbolic_link_w(state: &mut dyn Relocating, (name, target, _flags): (Va, Va, Flags)) -> Result<Answer, Halt> {
    symbolic_link(state, Encoding::Wide, (name, target))
}
