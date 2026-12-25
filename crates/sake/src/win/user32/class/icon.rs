//! クラスのアイコン: 登録で渡す大きいアイコンと小さいアイコン、小さいアイコンを作る時、SetClassLongA での取り替え。
//!
//! Windows 実機 (guest/iconclass.golden) で測った規則:
//! - RegisterClassExA は、アイコンでないハンドル (壊したアイコンも) を ERROR_INVALID_PARAMETER で断る。
//! - 小さいアイコンを渡さなかったクラスは、最初のウィンドウ (重なるウィンドウもポップアップも) を作るときに、大きいアイコンから小さい
//!   アイコンを一度だけ作る。最後のエラーは [`icons::copied`] のもの。大きいアイコンが登録の後に壊れていれば作れず、
//!   ウィンドウを作るたびに ERROR_INVALID_CURSOR_HANDLE にする。
//! - SetClassLongA(GCL_HICON) は、前と違うアイコンなら、その時に小さいアイコンを作り直す。NULL と同じアイコンは最後のエラーを変えない。
//!   渡した小さいアイコンがあれば作り直さない。GCL_HICONSM を NULL にすると大きいアイコンから作り直す (guest/classicon・classlong.golden)。

use sake_save::Save;
use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::user32::cursor::Hcursor;
use crate::win::user32::icons::{self, Copied};

/// クラスの小さいアイコン。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Small {
    /// 渡されず、まだ作っていない。
    #[save(1)]
    Missing,
    /// 登録で渡されたハンドル (hIconSm)。
    #[save(2)]
    Given(#[save(1)] u32),
    /// 大きいアイコンから作った。
    #[save(3)]
    Made,
}

impl Small {
    /// 小さいアイコンの無いクラスの大きいアイコンから作った結果 `copied` の後の小さいアイコンと、書く最後のエラー (書かなければ `None`)。
    ///
    /// # 契約
    /// - 後: 作れれば `Made` とその最後のエラー、作れなければ `Missing` のままで ERROR_INVALID_CURSOR_HANDLE @kani(user_class_small_icon) @test(sake::guests iconclass::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(Copied) -> (Small, Option<WinError>))]
    const fn first(copied: Copied) -> (Small, Option<WinError>) {
        match copied {
            Copied::Made(error) => (Small::Made, error),
            Copied::Nothing => (Small::Missing, Some(WinError::INVALID_CURSOR_HANDLE)),
        }
    }
}

/// クラスのアイコンの組。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ClassIcons {
    /// 大きいアイコン (hIcon。無ければ 0)。
    #[save(1)]
    pub big: u32,
    /// 小さいアイコン。
    #[save(2)]
    pub small: Small,
    /// SetClassLongA (GCL_HICON) で替えたか (実機の GetClassInfoA はその後に別のハンドルを書く)。
    #[save(3)]
    pub replaced: bool,
}

impl ClassIcons {
    /// アイコンの無いクラス。
    pub const NONE: ClassIcons = ClassIcons { big: 0, small: Small::Missing, replaced: false };

    /// 登録で渡されたアイコンの組。
    ///
    /// # 契約
    /// - 後: 0 の `small` は渡されなかったもの @kani(user_class_icons_registered)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (覚えるだけ)
    #[must_use]
    #[flux_rs::spec(fn(u32, u32) -> ClassIcons)]
    pub const fn registered(big: u32, small: u32) -> ClassIcons {
        ClassIcons { big, small: if small == 0 { Small::Missing } else { Small::Given(small) }, replaced: false }
    }
}

/// 登録で渡されたアイコン `big` と `small` を受け付けるか。
///
/// # 契約
/// - 拒む: アイコンでない `small`、カーソルか作った小さいアイコンか半ば壊した `big` (Windows で測っていない) ならその場合
/// - 後: `big` が 0 か生きているアイコンなら真、どの種類でもなければ偽 @test(sake::guests iconclass::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, u32, u32) -> Result<bool, User32Case>)]
pub(in crate::win::user32) fn registrable(user: &User, big: u32, small: u32) -> Result<bool, User32Case> {
    if small != 0 && icons::copied(user, Hcursor(small))? == Copied::Nothing {
        return Err(User32Case::OtherClassSmallIcon);
    }
    if big == 0 {
        return Ok(true);
    }
    match icons::copied(user, Hcursor(big))? {
        Copied::Made(_) => Ok(true),
        Copied::Nothing if icons::is_nothing(user, Hcursor(big)) => Ok(false),
        Copied::Nothing => Err(User32Case::UnmeasuredClassIcon),
    }
}

/// クラス `atom` のウィンドウを作り始めるときの小さいアイコン。
///
/// # 契約
/// - 拒む: 大きいアイコンの種類を [`icons::copied`] が拒むならその場合
/// - 後: 大きいアイコンの無いクラスは `None`。他はその大きいアイコンと、後の小さいアイコンと、書く最後のエラー (書かなければ `None`)。小さいアイコンが在ればそのまま、まだなら大きいアイコンから作る @test(sake::guests iconclass::the_default_host_matches_windows)
///
/// 篩型で絞らない: アトムはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, u16) -> Result<Option<(Hcursor, Small, Option<WinError>)>, User32Case>)]
fn small_for_window(user: &User, atom: u16) -> Result<Option<(Hcursor, Small, Option<WinError>)>, User32Case> {
    let Some(class) = user.local.classes.get(&atom).filter(|class| class.icons.big != 0) else { return Ok(None) };
    let big = Hcursor(class.icons.big);
    if class.icons.small != Small::Missing {
        return Ok(Some((big, class.icons.small, None)));
    }
    let (small, error) = Small::first(icons::copied(user, big)?);
    Ok(Some((big, small, error)))
}

/// クラス `atom` のウィンドウを作り始める: 小さいアイコンがまだなら大きいアイコンから作る。
///
/// # 契約
/// - 拒む: 大きいアイコンの種類を [`icons::copied`] が拒むなら `End`
/// - 後: 作った・作れなかったときに書く最後のエラー (書かなければ `None`)。大きいアイコンが無いか、小さいアイコンが在れば何も作らない @test(sake::guests iconclass::the_default_host_matches_windows) @test(sake::guests iconerr::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない @test(sake::guests iconclass::the_default_host_matches_windows)
///
/// 篩型で絞らない: アトムはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut User, &str, u16) -> Result<Option<WinError>, End>)]
pub(in crate::win::user32) fn window_begins(user: &mut User, api: &'static str, atom: u16) -> Result<Option<WinError>, End> {
    let next = small_for_window(user, atom).map_err(|case| unsupported(api, case))?;
    let Some((big, small, error)) = next else { return Ok(None) };
    user.cursors.window_uses(big);
    if let Some(class) = user.local.classes.get_mut(&atom) {
        class.icons.small = small;
    }
    Ok(error)
}

/// SetClassLong が替えるアイコン。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Slot {
    /// GCL_HICON。
    Big,
    /// GCL_HICONSM。
    Small,
}

/// アイコン `big` から作る小さいアイコンと、書く最後のエラー (書かなければ `None`)。
///
/// # 契約
/// - 拒む: アイコンでない `big` (Windows で測っていない) ならその場合
/// - 後: NULL なら小さいアイコンは無く、他は `Made` と [`icons::copied`] の最後のエラー @test(sake::guests iconclass::the_default_host_matches_windows) @test(sake::guests classicon::the_default_host_matches_windows)
fn made_from(user: &User, big: u32) -> Result<(Small, Option<WinError>), User32Case> {
    if big == 0 {
        return Ok((Small::Missing, None));
    }
    match icons::copied(user, Hcursor(big))? {
        Copied::Made(error) => Ok((Small::Made, error)),
        Copied::Nothing => Err(User32Case::UnmeasuredClassIcon),
    }
}

/// アイコンの組 `before` のクラスのアイコン `slot` を `value` に替えた後の組と、書く最後のエラー (書かなければ `None`)。
///
/// # 契約
/// - 拒む: 小さいアイコンを作る元がアイコンでない (Windows で測っていない) ならその場合
/// - 後: 大きいアイコンは、同じなら `before` のまま、違えば `value` になり、渡した小さいアイコンが無ければそれから小さいアイコンを作り直す。小さいアイコンは `value` になり、NULL なら大きいアイコンから作る @test(sake::guests iconclass::the_default_host_matches_windows) @test(sake::guests classicon::the_default_host_matches_windows) @test(sake::guests classlong::the_default_host_matches_windows)
fn replaced(user: &User, before: ClassIcons, slot: Slot, value: u32) -> Result<(ClassIcons, Option<WinError>), User32Case> {
    let (after, (small, error)) = match slot {
        Slot::Big => {
            let made = made_from(user, value)?;
            if value == before.big {
                return Ok((before, None));
            }
            let after = ClassIcons { big: value, replaced: true, ..before };
            (after, if matches!(before.small, Small::Given(_)) { (before.small, None) } else { made })
        }
        Slot::Small if value != 0 => (before, (Small::Given(value), None)),
        Slot::Small => (before, made_from(user, before.big)?),
    };
    Ok((ClassIcons { small, ..after }, error))
}

/// クラス `atom` のアイコン `slot` を `value` に替える (SetClassLongA・SetClassLongW)。
///
/// # 契約
/// - 拒む: 無いクラスか、[`replaced`] の拒むものならその場合
/// - 後: 前の大きいアイコンか渡されていた小さいアイコン (無ければ 0) と、書く最後のエラー (書かなければ `None`)。クラスの組は [`replaced`] のもの @test(sake::guests iconclass::the_default_host_matches_windows) @test(sake::guests classlong::the_default_host_matches_windows) @test(the_delphiapp_scenario_translated_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない @test(sake::guests iconclass::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut User, u16, Slot, u32) -> Result<(u32, Option<WinError>), User32Case>)]
pub(in crate::win::user32) fn replace(user: &mut User, atom: u16, slot: Slot, value: u32) -> Result<(u32, Option<WinError>), User32Case> {
    let before = user.local.classes.get(&atom).ok_or(User32Case::WindowWithoutClass)?.icons;
    let (after, error) = replaced(user, before, slot, value)?;
    if let Some(class) = user.local.classes.get_mut(&atom) {
        class.icons = after;
    }
    let old = match (slot, before.small) {
        (Slot::Big, _) => before.big,
        (Slot::Small, Small::Given(small)) => small,
        (Slot::Small, Small::Missing | Small::Made) => 0,
    };
    Ok((old, error))
}

/// CreateIcon のアイコン `icon` の、クラスの大きいアイコンとしての使われ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Usage {
    /// 使うクラスが無い。
    Free,
    /// 一つのクラスが使い、小さいアイコンはまだ作っていない。
    Registered,
    /// 一つのクラスが使い、小さいアイコンを作った。
    Shown,
}

/// アイコン `icon` を使うクラス。
///
/// # 契約
/// - 拒む: 二つより多いクラスか、小さいアイコンを渡して登録したクラスが使う (Windows で測っていない) ならその場合
/// - 後: 今のプロセスのクラスでの使われ方 @test(sake::guests iconclass::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
#[flux_rs::spec(fn(&User, Hcursor) -> Result<Usage, User32Case>)]
pub(in crate::win::user32) fn icon_usage(user: &User, icon: Hcursor) -> Result<Usage, User32Case> {
    let mut usage = Usage::Free;
    for class in user.local.classes.values() {
        let icons = class.icons;
        if icons.big != icon.0 && icons.small != Small::Given(icon.0) {
            continue;
        }
        usage = match (usage, icons.small) {
            (Usage::Free, Small::Missing) => Usage::Registered,
            (Usage::Free, Small::Made) => Usage::Shown,
            (Usage::Free, Small::Given(_)) | (Usage::Registered | Usage::Shown, _) => return Err(User32Case::DestroyClassIcon),
        };
    }
    Ok(usage)
}

#[cfg(kani)]
mod proofs;
