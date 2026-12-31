//! 項目の名前を記憶域で引き、ファイルとフォルダーの事実を調べる。

use sake::end::End;
use sake::host::{HostPath, fold_unit};
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::look::Kind;
use sake_kernel32::shellfile::{attribute_bits, child, children};
use sake_shell32_core::folders::Folder;
use sake_shell32_core::item::{E_FILE_NOT_FOUND, E_INVALIDARG, Facts, Item};

use crate::shell32::Shell32;
use crate::shell32::cases::Shell32Case;

/// FILE_ATTRIBUTE_READONLY。
const READONLY: u32 = 1;
/// FILE_ATTRIBUTE_HIDDEN。
const HIDDEN: u32 = 2;
/// FILE_ATTRIBUTE_SYSTEM。
const SYSTEM: u32 = 4;

/// 測った最後のエラーの番号の WinError。
pub(in crate::shell32) const fn win_error(number: u32) -> WinError {
    match number {
        1008 => WinError::NO_TOKEN,
        234 => WinError::MORE_DATA,
        _ => WinError::SUCCESS,
    }
}

/// 引けた名前。
struct Found {
    path: HostPath,
    /// 記憶域の名前の列。
    stored: Vec<Vec<u16>>,
    kind: Kind,
}

/// 名前の列 `parts` を C: から引く。無ければ測った HRESULT と最後のエラー。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &[Vec<u16>]) -> Result<Result<Found, (u32, WinError)>, End>)]
fn walk(ctx: &mut Ctx<'_, '_, Shell32>, parts: &[Vec<u16>]) -> Result<Result<Found, (u32, WinError)>, End> {
    let mut path = HostPath::new(Vec::new());
    let mut stored = Vec::with_capacity(parts.len());
    let mut kind = Kind::Directory;
    for (index, part) in parts.iter().enumerate() {
        if kind == Kind::File {
            return Ok(Err((E_INVALIDARG, WinError::MORE_DATA)));
        }
        let wanted: Vec<u16> = part.iter().map(|&unit| fold_unit(unit)).collect();
        let listed = children(&mut ctx.base(), &path)?;
        let matched = listed.into_iter().find(|(name, _)| name.to_units().into_iter().map(fold_unit).eq(wanted.iter().copied()));
        let Some((name, found)) = matched else {
            let last = index.checked_add(1) == Some(parts.len());
            let error = if last { WinError::FILE_NOT_FOUND } else { WinError::PATH_NOT_FOUND };
            return Ok(Err((E_FILE_NOT_FOUND, error)));
        };
        path = child(&path, &name);
        stored.push(name.to_units());
        kind = found;
    }
    Ok(Ok(Found { path, stored, kind }))
}

/// デスクトップのフォルダーの道筋の文字列。
pub(super) fn desktop(ctx: &Ctx<'_, '_, Shell32>) -> String {
    Folder::Desktop.path(crate::shell32::needs::word(ctx))
}

/// デスクトップのフォルダーの、C: からの名前の列 (畳んだ単位)。
fn desktop_parts(ctx: &Ctx<'_, '_, Shell32>) -> Vec<Vec<u16>> {
    desktop(ctx).split('\\').skip(1).map(|part| part.encode_utf16().map(fold_unit).collect()).collect()
}

/// 名前の列 `parts` がデスクトップのフォルダーかその中か。
fn on_desktop(ctx: &Ctx<'_, '_, Shell32>, parts: &[Vec<u16>]) -> bool {
    let desktop = desktop_parts(ctx);
    parts.len() >= desktop.len() && parts.iter().zip(&desktop).all(|(part, known)| part.iter().map(|&unit| fold_unit(unit)).eq(known.iter().copied()))
}

/// 下の名前の列の項目。デスクトップのフォルダーとその中は測っていないので止める。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, &[Vec<u16>]) -> Result<Result<Item, (u32, WinError)>, End>)]
pub(in crate::shell32) fn locate(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, parts: &[Vec<u16>]) -> Result<Result<Item, (u32, WinError)>, End> {
    if on_desktop(ctx, parts) {
        return Err(unsupported(api, Shell32Case::UnmeasuredItemName));
    }
    Ok(walk(ctx, parts)?.map(|found| Item::Node(found.stored)))
}

/// ドライブの無い名前がデスクトップに無いことを確かめる (在れば測っていない)。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, &[Vec<u16>]) -> Result<(), End>)]
pub(in crate::shell32) fn absent_from_desktop(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, parts: &[Vec<u16>]) -> Result<(), End> {
    let mut all: Vec<Vec<u16>> = desktop(ctx).split('\\').skip(1).map(|part| part.encode_utf16().collect()).collect();
    all.extend(parts.iter().cloned());
    match walk(ctx, &all)? {
        Ok(_) => Err(unsupported(api, Shell32Case::UnmeasuredItemName)),
        Err(_) => Ok(()),
    }
}

/// 項目がファイルかフォルダーなら、その事実。作った後に消えていれば止める。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, &[Vec<u16>]) -> Result<Facts, End>)]
pub(in crate::shell32) fn facts(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, parts: &[Vec<u16>]) -> Result<Facts, End> {
    let Ok(Found { path, kind, .. }) = walk(ctx, parts)? else {
        return Err(unsupported(api, Shell32Case::ItemGone));
    };
    facts_of(ctx, &path, kind)
}

/// `path` の種類 `kind` の項目の事実。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &HostPath, Kind) -> Result<Facts, End>)]
pub(in crate::shell32) fn facts_of(ctx: &mut Ctx<'_, '_, Shell32>, path: &HostPath, kind: Kind) -> Result<Facts, End> {
    let folder = kind == Kind::Directory;
    let subfolders = folder && children(&mut ctx.base(), path)?.iter().any(|(_, kind)| *kind == Kind::Directory);
    let bits = attribute_bits(&mut ctx.base(), path, kind);
    Ok(Facts { folder, subfolders, readonly: bits & READONLY != 0, hidden: bits & HIDDEN != 0, system: bits & SYSTEM != 0 })
}
