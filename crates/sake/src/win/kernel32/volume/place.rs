//! ドライブを指す名前の読み方 (GetDiskFreeSpace・GetDriveType・GetVolumeInformation が共に使う)。
//!
//! Windows 実機で測った (guest/volinfo.golden・guest/fileattr.golden・guest/trialmisc.golden): NULL は現在のドライブ、`x:` は
//! ドライブの根、`\\?\C:\` と `\\.\C:\` も根で、終わりの区切りの無い `\\?\C:` はドライブの装置そのもの。根の後ろの空白は
//! 読み捨てる。英字でなくても 1 文字と `:` で始まる名前は (無い) ドライブで、長い部分が `:` で終われば使えない名前。
//! 他は普通のファイルの名前として解き、在るものを記憶域に問う。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::folders::{Chars, read_text};
use crate::win::kernel32::look::{Kind, kind_of};
use crate::win::kernel32::path::{BACKSLASH, COLON, DOT, Ending, PathError, QUESTION, SPACE, resolve_wide, separator};

/// 名前の指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
    /// 空の名前。
    Empty,
    /// C: の根。
    Root,
    /// C: でない (無い) ドライブ。
    OtherDrive,
    /// 根でなくドライブの装置 (`\\?\C:`)。
    Device,
    /// 使えない名前。
    Invalid,
    /// 在るファイル。
    File,
    /// 在るディレクトリ (根の他)。
    Directory,
    /// 途中まで在って、最後の部分が無い。
    NoFile,
    /// 途中のディレクトリが無い。
    NoPath,
}

/// ドライブを指す名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Place {
    /// 指すもの。
    pub(super) target: Target,
    /// 根の形 (`C:` や `C:\`) か、区切りで終わる名前か。
    pub(super) closed: bool,
}

/// 綴りだけで決まる名前の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Spelling {
    /// 記憶域に問わずに決まる。
    Known(Place),
    /// ファイルの名前として解く (区切りで終わるか)。
    Path(bool),
    /// Windows で測っていない形。
    Unmeasured,
}

/// 名前の単位 `text` の形。
///
/// # 契約
/// - 拒む: `\\?\`・`\\.\` の後が `C:`・`x:\` でない名前、区切り二つで始まる他の名前は `Unmeasured`
/// - 後: 空は `Empty`、`C:` と、`C:` と区切りと空白だけの名前は `Root`、`\\?\C:`・`\\.\C:` は `Device`、1 文字と `:` で始まる他のドライブは `OtherDrive`、最初の部分が 3 文字以上で `:` で終われば `Invalid`、他は `Path` @kani(drive_names) @test(sake::guests volinfo::the_default_host_matches_windows) @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests trialmisc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 単位はゲストの値で、u16 の全ての値をとる
#[flux_rs::spec(fn(&[u16]) -> Spelling)]
pub(super) fn spelling(text: &[u16]) -> Spelling {
    let Some(&first) = text.first() else { return known(Target::Empty, false) };
    let second = text.get(1).copied().unwrap_or(0);
    let closed = text.last().copied().is_some_and(separator);
    if separator(first) && separator(second) {
        return device(text);
    }
    let tail = text.get(2..).unwrap_or_default();
    if second == COLON && !separator(first) {
        if !is_c(first) {
            return known(Target::OtherDrive, closed || tail.is_empty());
        }
        return if tail.is_empty() || blank(tail) { known(Target::Root, true) } else { Spelling::Path(closed) };
    }
    if part_ends_with_colon(text) { known(Target::Invalid, closed) } else { Spelling::Path(closed) }
}

/// 記憶域に問わずに決まる形。
///
/// # 契約
/// - 拒む: なし
/// - 後: `target` と `closed` の `Known` @kani(drive_names)
#[flux_rs::spec(fn(Target, bool) -> Spelling)]
const fn known(target: Target, closed: bool) -> Spelling {
    Spelling::Known(Place { target, closed })
}

/// 区切り二つで始まる名前 `text` の形。
///
/// # 契約
/// - 拒む: `\\?\` か `\\.\` の後が `C:` と `x:\` でなければ `Unmeasured`
/// - 後: `C:` はドライブの装置、`x:\` は [`root_of`] の根 @kani(drive_names) @test(sake::guests volinfo::the_default_host_matches_windows)
///
/// 篩型で絞らない: 単位はゲストの値で、u16 の全ての値をとる
#[flux_rs::spec(fn(&[u16]) -> Spelling)]
fn device(text: &[u16]) -> Spelling {
    let mut head = [0u16; 7];
    for (slot, unit) in head.iter_mut().zip(text) {
        *slot = *unit;
    }
    let [one, two, mark, three, drive, colon, last] = head;
    let prefixed = one == BACKSLASH && two == BACKSLASH && (mark == QUESTION || mark == DOT) && three == BACKSLASH && colon == COLON;
    if prefixed && text.len() == 6 && is_c(drive) {
        known(Target::Device, false)
    } else if prefixed && text.len() == 7 && last == BACKSLASH && !separator(drive) {
        known(root_of(drive), true)
    } else {
        Spelling::Unmeasured
    }
}

/// `C:` の後 `tail` が、区切り一つと空白だけか。
///
/// # 契約
/// - 拒む: なし
/// - 後: 区切りで始まり、残りが全て空白なら真 @kani(drive_names)
///
/// 篩型で絞らない: 単位はゲストの値で、u16 の全ての値をとる
#[flux_rs::spec(fn(&[u16]) -> bool)]
fn blank(tail: &[u16]) -> bool {
    let Some((first, rest)) = tail.split_first() else { return false };
    separator(*first) && rest.iter().all(|unit| *unit == SPACE)
}

/// 名前 `text` の最初の部分 (区切りの前まで) が `:` で終わるか。
///
/// # 契約
/// - 拒む: なし
/// - 後: 最初の区切りの前の単位が `:` なら真 (部分が空なら偽) @kani(drive_names)
///
/// 篩型で絞らない: 単位はゲストの値で、u16 の全ての値をとる
#[flux_rs::spec(fn(&[u16]) -> bool)]
fn part_ends_with_colon(text: &[u16]) -> bool {
    let mut colon = false;
    for unit in text {
        if separator(*unit) {
            break;
        }
        colon = *unit == COLON;
    }
    colon
}

/// ドライブの文字 `drive` が C か。
///
/// # 契約
/// - 後: C か c なら真 @kani(drive_names)
///
/// 篩型で絞らない: 単位はゲストの値で、u16 の全ての値をとる
#[flux_rs::sig(fn(u16) -> bool)]
const fn is_c(drive: u16) -> bool {
    matches!(drive, 0x43 | 0x63)
}

/// ドライブの文字 `drive` の根 (機械のドライブは C: だけ)。
///
/// # 契約
/// - 後: C か c なら `Root`、他は `OtherDrive` @kani(drive_names)
///
/// 篩型で絞らない: 単位はゲストの値で、u16 の全ての値をとる
#[flux_rs::spec(fn(u16) -> Target)]
const fn root_of(drive: u16) -> Target {
    if is_c(drive) { Target::Root } else { Target::OtherDrive }
}

/// A 版か W 版の関数 `api` の名前 `root` (NULL なら現在のドライブの根) の指すもの。
///
/// # 契約
/// - 拒む: 測っていない形、`read_text` と `resolve_wide` の扱わない名前は `api` の `Unsupported`。記憶域の失敗は `End`
/// - 後: [`spelling`] で決まるもの、またはファイルの名前として解いて記憶域に在るもの。読めなければ access violation の返事 @test(sake::guests volinfo::the_default_host_matches_windows) @test(sake::guests fileattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Va, Chars) -> Result<Result<Place, Reply>, End>)]
pub(super) fn look(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, root: Va, chars: Chars) -> Result<Result<Place, Reply>, End> {
    if root.get() == 0 {
        return Ok(Ok(Place { target: Target::Root, closed: true }));
    }
    let text = match read_text(ctx, api, root.get(), chars)? {
        Ok(text) => text,
        Err(reply) => return Ok(Err(reply)),
    };
    let closed = match spelling(text.units()) {
        Spelling::Known(place) => return Ok(Ok(place)),
        Spelling::Unmeasured => return Err(unsupported(api, Kernel32Case::DriveNameUnmeasured)),
        Spelling::Path(closed) => closed,
    };
    let path = match resolve_wide(&text, &ctx.dll().current_dir) {
        Ok(path) => path,
        Err(PathError::Guest(WinError::INVALID_NAME)) => return Ok(Ok(Place { target: Target::Invalid, closed })),
        Err(PathError::Guest(_)) => return Err(unsupported(api, Kernel32Case::DriveNameUnmeasured)),
        Err(PathError::Unsupported(case)) => return Err(unsupported(api, case)),
    };
    if path.parts().is_empty() {
        return Ok(Ok(Place { target: Target::Root, closed }));
    }
    let target = match kind_of(ctx, &path, Ending::Name)? {
        Ok(Kind::Directory) => Target::Directory,
        Ok(Kind::File) => Target::File,
        Err(WinError::FILE_NOT_FOUND) => Target::NoFile,
        Err(_) => Target::NoPath,
    };
    Ok(Ok(Place { target, closed }))
}
