//! `UpdateResourceA` と `UpdateResourceW`。

use sake_kernel32_core::cases::Kernel32Case;
use sake_pe::update::ResourceId;
use sake_pe::{Key, MAX_IMAGE};
use sake_winapi::args::{DataLength, Handle, Number};
use sake_winapi::error::WinError;
use sake_core::end::Broken;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Held, Updating, locked};
use crate::path::{PathError, decode};

/// 資源の名前の最も長い文字の数 (ディレクトリの文字列の長さは 16 ビット)。
const NAME_LIMIT: usize = 0xFFFF;

/// `UpdateResource` の引数。
pub type UpdateArgs = (Handle, Va, Va, Number, Va, DataLength);

/// 文字列の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Width {
    Ansi,
    Wide,
}

/// `UpdateResourceA(更新, 種類, 名前, 言語, データ, 大きさ)`。
///
/// # Errors
///
/// 触れられないメモリと、扱わない名前。
pub fn update_resource_a(state: &mut dyn Updating, args: UpdateArgs) -> Result<Answer, Halt> {
    update(state, Width::Ansi, args)
}

/// `UpdateResourceW(更新, 種類, 名前, 言語, データ, 大きさ)`。
///
/// # Errors
///
/// 触れられないメモリと、扱わない名前。
pub fn update_resource_w(state: &mut dyn Updating, args: UpdateArgs) -> Result<Answer, Halt> {
    update(state, Width::Wide, args)
}

const fn refused(error: WinError) -> Answer {
    Answer::fail(error, 0)
}

fn update(state: &mut dyn Updating, width: Width, (handle, kind, name, language, data, size): UpdateArgs) -> Result<Answer, Halt> {
    if kind.get() == 0 || name.get() == 0 {
        return Ok(refused(WinError::INVALID_PARAMETER));
    }
    // A 版は文字列を UTF-16 へ直してから、データと大きさの食い違いとハンドルを見る。W 版は文字列を後で読む。
    let mismatched = (data.get() == 0) != (size.0 == 0);
    let early = match width {
        Width::Ansi => Some(keys(state, width, [kind, name])?),
        Width::Wide => None,
    };
    // 食い違いはハンドルより先に断る。
    if mismatched || locked(state, handle)? == Held::Nothing {
        return Ok(refused(WinError::INVALID_PARAMETER));
    }
    let [kind, name] = match early {
        Some(read) => read,
        None => keys(state, width, [kind, name])?,
    };
    let leaf = if data.get() == 0 {
        None
    } else {
        if size.0 > MAX_IMAGE {
            return Ok(refused(WinError::NOT_ENOUGH_MEMORY));
        }
        let size = usize::try_from(size.0).map_err(|_| Halt::Broken(Broken::State("32 ビットのホストの大きさ")))?;
        Some(state.guest().read_vec(data, size)?)
    };
    let [low, high, ..] = language.0.to_le_bytes();
    let id = ResourceId { kind, name, language: u16::from_le_bytes([low, high]) };
    let open = state.updates().open.get_mut(&handle.0).ok_or(Halt::Broken(Broken::State("確かめた更新が無い")))?;
    if open.poisoned {
        return Ok(refused(WinError::INTERNAL_ERROR));
    }
    match leaf {
        Some(leaf) => open.tree.set(id, leaf),
        None => {
            if !open.tree.delete(&id) {
                open.poisoned = true;
                return Ok(refused(WinError::INVALID_PARAMETER));
            }
        }
    }
    Ok(Answer::fail(WinError::SUCCESS, 1))
}

/// 名前を文字にできない訳。
fn unnamed(error: PathError) -> Halt {
    match error {
        PathError::Unsupported(case) => Halt::Refused(case.into()),
        PathError::Guest(_) => Halt::Refused(Kernel32Case::PathWithoutName.into()),
    }
}

/// 種類と名前を順に読む。
fn keys(state: &mut dyn Updating, width: Width, [kind, name]: [Va; 2]) -> Result<[Key; 2], Halt> {
    let kind = key(state, width, kind)?;
    Ok([kind, key(state, width, name)?])
}

/// 資源の種類か名前の引数 `given`。0x10000 未満は番号、他は文字列で、ASCII の英小文字は大文字にする。
fn key(state: &mut dyn Updating, width: Width, given: Va) -> Result<Key, Halt> {
    if let [low, high, 0, 0] = given.get().to_le_bytes() {
        return Ok(Key::Id(u16::from_le_bytes([low, high])));
    }
    let too_long = || Halt::Refused(Kernel32Case::UpdateNameTooLong.into());
    let limit = NAME_LIMIT.saturating_add(1);
    let mut units = match width {
        Width::Ansi => {
            let text = state.guest().c_string(given, limit)?.ok_or_else(too_long)?;
            let page = state.name_page();
            decode(&text, page).map_err(unnamed)?
        }
        Width::Wide => state.guest().wide_string(given, limit)?.ok_or_else(too_long)?,
    };
    for unit in &mut units {
        if let 0x61..=0x7A = *unit {
            *unit = unit.wrapping_sub(0x20);
        }
    }
    Ok(Key::Name(units))
}
