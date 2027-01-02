//! 互換層が表で作る DLL の読み込みと解放: 台帳の数と、Windows が覚えるパスと、最後のエラーを決める。

use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::ledger::naming::{backslashed, named_path};
use sake_kernel32_core::ledger::paths::APISET_PATHS;
use sake_kernel32_core::ledger::releasing::Released;
use sake_kernel32_core::ledger::routes::{First, FreshError, Route, first_load, full_name_fresh};
use sake_save::Save;
use sake_winapi::args::Hinstance;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt, Step};

use super::{Errand, Loading, Next, Turn, done, refused};
use crate::known::absent;

/// 名前だけで読み込む表の DLL: パスの綴りを manifest の求める版が決める。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Entering {
    /// ".dll" を外した小文字の名前。
    stem: String,
    /// プログラムの渡した名前。
    text: String,
    /// 読み込んだ後の最後のエラー (`None` なら変えない)。
    left: Option<WinError>,
}

/// 無い DLL `wanted` の答え: NULL と ERROR_MOD_NOT_FOUND。sake が持たない Windows の DLL なら止まる。
pub(super) fn missing(wanted: &str) -> Turn {
    match absent(wanted) {
        Some(_) => done(Answer::fail(WinError::MOD_NOT_FOUND, 0)),
        None => Err(refused(Kernel32Case::UnservedSystemDll)),
    }
}

/// 表の DLL `stem` を、覚えるパス `path` で一つ数え、そのハンドルを返す。最後のエラーは `left`。
fn counted(loads: &mut dyn Loading, stem: &str, (path, left): (Option<String>, Option<WinError>)) -> Turn {
    loads.ledger_mut().count(stem, path).map_err(refused)?;
    let page = loads.page(stem)?;
    done(Answer { error: left, ..Answer::new(page.0) })
}

/// 名前 `text` で読み込む表の DLL を、パスを決めて数える。comctl32 のパスは manifest の求める版で変わる。
fn entered(loads: &mut dyn Loading, entering: Entering) -> Turn {
    if entering.stem == "comctl32" { Ok(Step::Ask(Errand::Controls, Next::Entering(entering))) } else { versioned(loads, entering, Some(false)) }
}

/// コモンコントロールの版 `version6` (測っていなければ `None`) を調べ終えた。
pub(super) fn versioned(loads: &mut dyn Loading, Entering { stem, text, left }: Entering, version6: Option<bool>) -> Turn {
    let path = version6.map(|version6| named_path(&stem, &text, version6));
    counted(loads, &stem, (path, left))
}

/// 名前だけの、ゲストの DLL でない `stem` を読み込む (`LoadLibraryA` など)。`wanted` は拡張子つきの小文字、`text` は渡された名前。
pub(super) fn bare(loads: &mut dyn Loading, (stem, wanted): (&str, &str), text: String) -> Turn {
    if let Some(&(_, path)) = APISET_PATHS.iter().find(|(host, _)| *host == stem)
        && !loads.served(stem)
    {
        // API の集まりの行き先のうち、表の無い DLL は、API の集まりの名前で読み込んだ後なら同じハンドル (guest/apisetcom.golden)。初めて名前で
        // 読み込むことは測っていない。
        if !loads.ledger().loaded(stem) {
            return Err(refused(Kernel32Case::UnloadedApisetHost));
        }
        return counted(loads, stem, (Some(path.to_owned()), None));
    }
    if !loads.served(stem) && !loads.ledger().class_companion(stem) {
        return missing(wanted);
    }
    let left = loads.ledger().after(loads.deeds()).left_by_load(stem, loads.left_rule(stem)).map_err(refused)?;
    entered(loads, Entering { stem: stem.to_owned(), text, left })
}

/// 測った名前 `text` の行き先 `route` を読み込む (`LoadLibraryExW`)。行き先が Windows で初めて読み込まれたなら最後のエラーを測った値にする。
pub(super) fn routed(loads: &mut dyn Loading, route: &Route, text: String) -> Turn {
    // 行き先が sake のゲストの DLL (kernelbase.dll) なら、その DLL (GetModuleHandleA と同じハンドル)。
    if let Some(guest) = loads.placed(&[route.target, ".dll"].concat()) {
        return done(Answer::new(guest.base));
    }
    let left = match first_load(route.target) {
        First::Keep => None,
        First::Set(error) => loads.ledger().first_load_in_windows(route.target).ok_or(refused(Kernel32Case::ApisetHostMaybeLoaded))?.then_some(error),
    };
    if route.name == route.target {
        return entered(loads, Entering { stem: route.target.to_owned(), text, left });
    }
    let path = APISET_PATHS.iter().find(|(host, _)| *host == route.target).map(|(_, path)| (*path).to_owned());
    counted(loads, route.target, (path, left))
}

/// システムのディレクトリの下の完全な名前 `text` の DLL (`stem`、拡張子つきは `wanted`) を読み込む。
pub(super) fn full_name(loads: &mut dyn Loading, (stem, wanted): (&str, &str), text: &str) -> Turn {
    if !loads.served(stem) {
        return missing(wanted);
    }
    let left = match full_name_fresh(stem) {
        _ if loads.ledger().loaded(stem) => None,
        FreshError::Kept => None,
        FreshError::Set(error) => Some(error),
        FreshError::Unmeasured => return Err(refused(Kernel32Case::ServedDllByFullName)),
    };
    counted(loads, stem, (Some(backslashed(text)), left))
}

/// ハンドル `base` の表の DLL を一つ放した結果。表の DLL でなければ `None`。
pub(super) fn released(loads: &mut dyn Loading, base: Hinstance) -> Result<Option<(String, Released)>, Halt> {
    let Some(stem) = loads.ledger().named(base).map(str::to_owned) else { return Ok(None) };
    let deeds = loads.deeds();
    let released = loads.ledger_mut().release(&stem, deeds).map_err(refused)?;
    Ok(Some((stem, released)))
}

/// ハンドル `base` の表の DLL を一つ放す。読み込んでいなければ FALSE と ERROR_MOD_NOT_FOUND。
pub(super) fn free(loads: &mut dyn Loading, base: Hinstance) -> Turn {
    match released(loads, base)? {
        None | Some((_, Released::Missing)) => done(Answer::fail(WinError::MOD_NOT_FOUND, 0)),
        Some((_, Released::Held)) => done(Answer::new(1)),
        Some((stem, Released::Gone { left })) => Ok(Step::Ask(Errand::Unloaded(stem), Next::Unloaded(Answer { error: left, ..Answer::new(1) }))),
    }
}
